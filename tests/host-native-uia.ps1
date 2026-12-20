param(
  [string]$AppPath = (Join-Path $PSScriptRoot "..\target\debug\jotter.exe"),
  [string]$EvidenceDir = (Join-Path $env:TEMP "jotter-uia-evidence")
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class JotterNativeWindow {
  [DllImport("user32.dll")]
  public static extern bool SetForegroundWindow(IntPtr hWnd);
  [DllImport("user32.dll")]
  public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
  [DllImport("user32.dll")]
  public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")]
  public static extern IntPtr GetWindow(IntPtr hWnd, uint uCmd);
}
"@

$ExpectedMenus = @("File", "Edit", "Paragraph", "Format", "View", "Themes", "Help")
$GW_HWNDPREV = 3

$runId = [Guid]::NewGuid().ToString("N").Substring(0, 8)
$tempRoot = Join-Path $env:TEMP "jotter-uia-$runId"
$config = Join-Path $tempRoot "config"
$themes = Join-Path $tempRoot "themes"
New-Item -ItemType Directory -Force $config, $themes, $EvidenceDir | Out-Null

# Seed a synthetic theme CSS file (never proprietary/third-party) so Themes menu lists it too.
Set-Content -Path (Join-Path $themes "synthetic-smoke.css") -Value "body { background-color: #fbfbfc; }" -Encoding UTF8
$fixturePath = Join-Path $tempRoot "synthetic-fixture.md"
Set-Content -Path $fixturePath -Value "# Synthetic Host Gate`n`nClean-room fixture." -Encoding UTF8

$env:JOTTER_CONFIG_DIR = $config
$env:JOTTER_THEMES_DIR = $themes
$script:process = $null
$script:window = $null
$script:mainHwnd = [IntPtr]::Zero
$script:shell = New-Object -ComObject WScript.Shell
$script:openMenu = $null
$script:popupItems = @()
$script:childPids = [System.Collections.Generic.HashSet[int]]::new()
$results = [System.Collections.Generic.List[string]]::new()

function Record-ChildProcesses {
  if (-not $script:process) { return }
  $procs = @(Get-CimInstance Win32_Process -Filter "ParentProcessId = $($script:process.Id)" -ErrorAction SilentlyContinue)
  foreach ($p in $procs) {
    $null = $script:childPids.Add([int]$p.ProcessId)
  }
}

function Set-WindowForeground($element) {
  $handle = [IntPtr]$element.Current.NativeWindowHandle
  [JotterNativeWindow]::ShowWindow($handle, 9) | Out-Null
  [JotterNativeWindow]::SetForegroundWindow($handle) | Out-Null
}

function Set-MainForeground {
  if ($script:window) {
    Set-WindowForeground $script:window
  }
}

function Get-ProcessWindows {
  if (-not $script:process) { return @() }
  $root = [System.Windows.Automation.AutomationElement]::RootElement
  $condition = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::ProcessIdProperty,
    $script:process.Id
  )
  return @($root.FindAll(
    [System.Windows.Automation.TreeScope]::Children,
    $condition
  ) | Where-Object {
    $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Window
  })
}

function Get-MainWindow {
  $deadline = (Get-Date).AddSeconds(25)
  do {
    $windows = Get-ProcessWindows
    $match = $windows | Where-Object { $_.Current.Name -match "jotter" } | Select-Object -First 1
    if ($match) { return $match }
    Start-Sleep -Milliseconds 250
  } while ((Get-Date) -lt $deadline)
  throw "jotter main window did not appear"
}

function Wait-MainMenu {
  $deadline = (Get-Date).AddSeconds(25)
  do {
    $names = @((Get-MenuItems).Current.Name)
    $missing = @($ExpectedMenus | Where-Object { $names -notcontains $_ })
    if ($missing.Count -eq 0) { return }
    Start-Sleep -Milliseconds 250
  } while ((Get-Date) -lt $deadline)
  $found = (@((Get-MenuItems).Current.Name) | Select-Object -Unique) -join ", "
  throw "expected all 7 native menus ($($ExpectedMenus -join ', ')); found: $found"
}

function Start-Jotter {
  if (-not (Test-Path $AppPath)) {
    throw "jotter executable not found at $AppPath"
  }
  $script:process = Start-Process -FilePath $AppPath -ArgumentList @($fixturePath) -PassThru
  $script:window = Get-MainWindow
  $script:mainHwnd = [IntPtr]$script:window.Current.NativeWindowHandle
  Wait-MainMenu
  Start-Sleep -Milliseconds 500
  Record-ChildProcesses
}

function Stop-Jotter {
  if ($script:process -and -not $script:process.HasExited) {
    Stop-Process -Id $script:process.Id -Force -ErrorAction SilentlyContinue
    $script:process.WaitForExit(5000) | Out-Null
  }
}

function Assert-NoOrphans([int]$rootPid) {
  $deadline = (Get-Date).AddSeconds(10)
  do {
    $aliveRoot = Get-Process -Id $rootPid -ErrorAction SilentlyContinue
    $aliveChildren = @(Get-CimInstance Win32_Process -Filter "ParentProcessId = $rootPid" -ErrorAction SilentlyContinue)
    $aliveTracked = @()
    foreach ($cpid in $script:childPids) {
      $p = Get-Process -Id $cpid -ErrorAction SilentlyContinue
      if ($p -and $p.ProcessName -match "jotter|msedgewebview2") {
        $aliveTracked += "$($p.ProcessName)($cpid)"
      }
    }
    if (-not $aliveRoot -and $aliveChildren.Count -eq 0 -and $aliveTracked.Count -eq 0) {
      return
    }
    Start-Sleep -Milliseconds 250
  } while ((Get-Date) -lt $deadline)

  $details = @()
  if ($aliveRoot) { $details += "jotter($rootPid)" }
  foreach ($c in $aliveChildren) { $details += "child $($c.Name)($($c.ProcessId))" }
  if ($aliveTracked.Count -gt 0) { $details += "tracked $($aliveTracked -join ', ')" }
  throw "orphaned processes remained after exit: $($details -join '; ')"
}

function Save-WindowPng($element, [string]$name) {
  $rect = $element.Current.BoundingRectangle
  $width = [Math]::Max(1, [int]$rect.Width)
  $height = [Math]::Max(1, [int]$rect.Height)
  if ($width -lt 20 -or $height -lt 20) {
    throw "window $name has degenerate bounds ${width}x${height}"
  }
  $bitmap = New-Object System.Drawing.Bitmap($width, $height)
  $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
  $graphics.CopyFromScreen([int]$rect.Left, [int]$rect.Top, 0, 0, $bitmap.Size)
  $path = Join-Path $EvidenceDir $name
  $bitmap.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
  $graphics.Dispose()
  $bitmap.Dispose()
  return $path
}

function Get-MenuItems {
  $barCond = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
    [System.Windows.Automation.ControlType]::MenuBar
  )
  $itemCond = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
    [System.Windows.Automation.ControlType]::MenuItem
  )
  for ($attempt = 0; $attempt -lt 4; $attempt++) {
    try {
      $bars = @($script:window.FindAll(
        [System.Windows.Automation.TreeScope]::Children,
        $barCond
      ))
      foreach ($bar in $bars) {
        if ($bar.Current.AutomationId -eq "SystemMenuBar" -or $bar.Current.Name -eq "System") {
          continue
        }
        $items = @($bar.FindAll([System.Windows.Automation.TreeScope]::Children, $itemCond))
        if ($items.Count -gt 0) { return $items }
      }
      $all = $script:window.FindAll(
        [System.Windows.Automation.TreeScope]::Descendants,
        $itemCond
      )
      return @($all)
    } catch {
      if ($attempt -eq 3) { throw }
      Start-Sleep -Milliseconds 500
    }
  }
}

function Collapse-TopMenu([string]$name) {
  $item = Get-MenuItems | Where-Object { $_.Current.Name -eq $name } | Select-Object -First 1
  if (-not $item) { return }
  $state = $item.GetCurrentPropertyValue(
    [System.Windows.Automation.ExpandCollapsePattern]::ExpandCollapseStateProperty
  )
  if ($state -eq [System.Windows.Automation.ExpandCollapseState]::Expanded) {
    $pattern = $item.GetCurrentPattern(
      [System.Windows.Automation.ExpandCollapsePattern]::Pattern
    )
    $pattern.Collapse()
    Start-Sleep -Milliseconds 250
  }
}

function Expand-TopMenu([string]$name) {
  $script:shell.AppActivate($script:process.Id) | Out-Null
  Set-MainForeground
  Start-Sleep -Milliseconds 150
  if ($script:openMenu -and $script:openMenu -ne $name) {
    Collapse-TopMenu $script:openMenu
  }
  $item = $null
  for ($attempt = 0; $attempt -lt 6; $attempt++) {
    $item = Get-MenuItems | Where-Object { $_.Current.Name -eq $name } | Select-Object -First 1
    if (-not $item) {
      if ($attempt -eq 5) {
        $found = (@((Get-MenuItems) | ForEach-Object { $_.Current.Name }) | Select-Object -Unique) -join ", "
        throw "menu $name not found (visible menu items: $found)"
      }
      Start-Sleep -Milliseconds 500
      $script:window = Get-MainWindow
      $script:mainHwnd = [IntPtr]$script:window.Current.NativeWindowHandle
      $script:shell.AppActivate($script:process.Id) | Out-Null
      Set-MainForeground
      continue
    }
    $state = $item.GetCurrentPropertyValue(
      [System.Windows.Automation.ExpandCollapsePattern]::ExpandCollapseStateProperty
    )
    if ($state -eq [System.Windows.Automation.ExpandCollapseState]::Expanded) { break }
    try {
      $item.SetFocus()
      $expand = $item.GetCurrentPattern(
        [System.Windows.Automation.ExpandCollapsePattern]::Pattern
      )
      $expand.Expand()
      Start-Sleep -Milliseconds 400
      break
    } catch {
      if ($attempt -eq 4) { throw }
      Start-Sleep -Milliseconds 600
      $script:shell.AppActivate($script:process.Id) | Out-Null
      $script:window = Get-MainWindow
    }
  }
  $popupCondition = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
    [System.Windows.Automation.ControlType]::MenuItem
  )
  $script:popupItems = @()
  for ($poll = 0; $poll -lt 8; $poll++) {
    $script:popupItems = @($item.FindAll(
      [System.Windows.Automation.TreeScope]::Descendants,
      $popupCondition
    ))
    if ($script:popupItems.Count -gt 0) { break }
    Start-Sleep -Milliseconds 250
    if ($poll -eq 3) {
      try {
        $expand = $item.GetCurrentPattern(
          [System.Windows.Automation.ExpandCollapsePattern]::Pattern
        )
        $expand.Expand()
      } catch {}
    }
  }
  $script:openMenu = $name
}

function Invoke-MenuItem([string]$name) {
  for ($attempt = 0; $attempt -lt 5; $attempt++) {
    $item = $script:popupItems | Where-Object { $_.Current.Name -eq $name } | Select-Object -First 1
    if ($item) {
      $invoke = $item.GetCurrentPattern(
        [System.Windows.Automation.InvokePattern]::Pattern
      )
      $invoke.Invoke()
      $script:openMenu = $null
      return
    }
    Start-Sleep -Milliseconds 400
    if ($script:openMenu) { Expand-TopMenu $script:openMenu }
  }
  throw "menu item $name not found"
}

function Test-WindowAboveMain([IntPtr]$hwnd) {
  $cursor = [JotterNativeWindow]::GetWindow($script:mainHwnd, $GW_HWNDPREV)
  while ($cursor -ne [IntPtr]::Zero) {
    if ($cursor -eq $hwnd) { return $true }
    $cursor = [JotterNativeWindow]::GetWindow($cursor, $GW_HWNDPREV)
  }
  return $false
}

function Test-AuxWindow([string]$menu, [string]$item, [string]$title, [string]$shot) {
  Expand-TopMenu $menu
  Invoke-MenuItem $item
  $deadline = (Get-Date).AddSeconds(12)
  $dialog = $null
  do {
    $dialog = Get-ProcessWindows | Where-Object {
      $_.Current.Name -eq $title -and [IntPtr]$_.Current.NativeWindowHandle -ne $script:mainHwnd
    } | Select-Object -First 1
    if ($dialog) { break }
    Start-Sleep -Milliseconds 250
  } while ((Get-Date) -lt $deadline)
  if (-not $dialog) { throw "$title window did not appear" }

  Record-ChildProcesses
  $rect = $dialog.Current.BoundingRectangle
  if ($rect.Width -lt 200 -or $rect.Height -lt 150) {
    throw "$title window has unexpected size: $($rect.Width)x$($rect.Height)"
  }
  $hwnd = [IntPtr]$dialog.Current.NativeWindowHandle
  if (-not (Test-WindowAboveMain $hwnd)) {
    Set-WindowForeground $dialog
    Start-Sleep -Milliseconds 250
  }
  if (-not (Test-WindowAboveMain $hwnd)) {
    throw "$title window did not stay above main window"
  }
  $null = Save-WindowPng $dialog $shot
  $close = $dialog.GetCurrentPattern([System.Windows.Automation.WindowPattern]::Pattern)
  $close.Close()

  $closeDeadline = (Get-Date).AddSeconds(8)
  do {
    $stillOpen = Get-ProcessWindows | Where-Object {
      [IntPtr]$_.Current.NativeWindowHandle -eq $hwnd
    } | Select-Object -First 1
    if (-not $stillOpen) { break }
    Start-Sleep -Milliseconds 200
  } while ((Get-Date) -lt $closeDeadline)
  if ($stillOpen) { throw "$title window did not close cleanly" }
  Start-Sleep -Milliseconds 350
  $script:window = Get-MainWindow
  $script:mainHwnd = [IntPtr]$script:window.Current.NativeWindowHandle
  Set-MainForeground
  $script:results.Add("PASS $menu > $item opened visible top-level window '$title' above main and closed cleanly ($shot)")
}

try {
  Start-Jotter
  $mainPid = $script:process.Id
  $expectedTitle = "synthetic-fixture.md $([char]0x2014) Jotter"
  if ($script:window.Current.Name -ne $expectedTitle) {
    throw "expected main window title '$expectedTitle', got '$($script:window.Current.Name)'"
  }
  $script:results.Add("PASS main window opened fixture: '$($script:window.Current.Name)' (pid=$mainPid)")
  $null = Save-WindowPng $script:window "host-native-main.png"

  # 1. Verify all 7 native Typora 1 OS menus exist and open.
  foreach ($menuName in $ExpectedMenus) {
    Expand-TopMenu $menuName
    $labels = @($script:popupItems | ForEach-Object { $_.Current.Name } | Where-Object { $_ })
    if ($labels.Count -eq 0) {
      throw "native menu '$menuName' opened with zero items"
    }
    $script:results.Add("PASS native menu '$menuName' opened ($($labels.Count) items: $($labels -join ', '))")
    Collapse-TopMenu $menuName
  }

  # 2. Verify Preferences and About open as separate visible top-level windows above main and close cleanly.
  Test-AuxWindow "File" "Preferences..." "Jotter Preferences" "host-native-preferences.png"
  Test-AuxWindow "Help" "About Jotter" "About Jotter" "host-native-about.png"

  # 3. Verify File > New opens a second top-level document window (multi-window Typora 1 flow).
  Expand-TopMenu "File"
  Invoke-MenuItem "New"
  $deadline = (Get-Date).AddSeconds(12)
  $secondWindow = $null
  do {
    $secondWindow = Get-ProcessWindows | Where-Object {
      [IntPtr]$_.Current.NativeWindowHandle -ne $script:mainHwnd -and $_.Current.Name -match "jotter"
    } | Select-Object -First 1
    if ($secondWindow) { break }
    Start-Sleep -Milliseconds 250
  } while ((Get-Date) -lt $deadline)
  if (-not $secondWindow) {
    throw "File > New did not open a second document window"
  }
  Record-ChildProcesses
  $secondHwnd = [IntPtr]$secondWindow.Current.NativeWindowHandle
  $null = Save-WindowPng $secondWindow "host-native-second-window.png"
  $script:results.Add("PASS File > New opened second window '$($secondWindow.Current.Name)' (hwnd=$secondHwnd)")

  # Close the second window cleanly and verify main window remains alive.
  $secondClose = $secondWindow.GetCurrentPattern([System.Windows.Automation.WindowPattern]::Pattern)
  $secondClose.Close()
  $closeDeadline = (Get-Date).AddSeconds(8)
  do {
    $stillOpen = Get-ProcessWindows | Where-Object {
      [IntPtr]$_.Current.NativeWindowHandle -eq $secondHwnd
    } | Select-Object -First 1
    if (-not $stillOpen) { break }
    Start-Sleep -Milliseconds 200
  } while ((Get-Date) -lt $closeDeadline)
  if ($stillOpen) { throw "second window did not close cleanly" }
  $script:results.Add("PASS second window closed cleanly while main window remained open")

  # 4. Exit via File > Exit and verify ZERO orphaned jotter.exe or child WebView2 processes.
  Expand-TopMenu "File"
  Invoke-MenuItem "Exit"
  $script:process.WaitForExit(10000) | Out-Null
  if (-not $script:process.HasExited) { throw "jotter did not exit from File > Exit" }
  $exitCode = $script:process.ExitCode
  Assert-NoOrphans $mainPid
  $script:results.Add("PASS File > Exit closed cleanly with exit code $exitCode and zero orphaned child processes")
} catch {
  $script:results.Add("FAIL $($_.Exception.Message)")
  if ($script:process -and -not $script:process.HasExited) {
    Stop-Process -Id $script:process.Id -Force -ErrorAction SilentlyContinue
  }
  throw
} finally {
  Stop-Jotter
  Remove-Item -Path $tempRoot -Recurse -Force -ErrorAction SilentlyContinue
  $log = Join-Path $EvidenceDir "host-native-uia.log"
  $script:results | Set-Content -Path $log -Encoding UTF8
  $script:results | ForEach-Object { Write-Output $_ }
}
