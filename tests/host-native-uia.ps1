param(
  [string]$AppPath = (Join-Path $PSScriptRoot "..\target\debug\jotter.exe"),
  [string]$EvidenceDir = (Join-Path $PSScriptRoot "..\docs\evidence")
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
}
"@

function Set-MainForeground {
  $handle = [IntPtr]$script:window.Current.NativeWindowHandle
  [JotterNativeWindow]::ShowWindow($handle, 9) | Out-Null
  [JotterNativeWindow]::SetForegroundWindow($handle) | Out-Null
}

$config = Join-Path $env:TEMP "jotter-uia-config"
$themes = Join-Path $env:TEMP "jotter-uia-themes"
New-Item -ItemType Directory -Force $config, $themes | Out-Null
$env:JOTTER_CONFIG_DIR = $config
$env:JOTTER_THEMES_DIR = $themes
$script:process = $null
$script:shell = New-Object -ComObject WScript.Shell
$results = [System.Collections.Generic.List[string]]::new()

function Get-MainWindow {
  $root = [System.Windows.Automation.AutomationElement]::RootElement
  $condition = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::NameProperty,
    "jotter"
  )
  $deadline = (Get-Date).AddSeconds(20)
  do {
    $window = $root.FindFirst([System.Windows.Automation.TreeScope]::Children, $condition)
    if ($window) { return $window }
    Start-Sleep -Milliseconds 250
  } while ((Get-Date) -lt $deadline)
  throw "jotter window did not appear"
}

function Start-Jotter {
  $script:process = Start-Process -FilePath $AppPath -PassThru
  $script:window = Get-MainWindow
  Wait-MainMenu
}

function Stop-Jotter {
  if ($script:process -and -not $script:process.HasExited) {
    Stop-Process -Id $script:process.Id -Force
    $script:process.WaitForExit(5000) | Out-Null
  }
}

function Restart-Jotter {
  Stop-Jotter
  Start-Jotter
}

function Save-WindowPng($element, [string]$name) {
  $rect = $element.Current.BoundingRectangle
  $width = [Math]::Max(1, [int]$rect.Width)
  $height = [Math]::Max(1, [int]$rect.Height)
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
  $condition = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
    [System.Windows.Automation.ControlType]::MenuItem
  )
  for ($attempt = 0; $attempt -lt 4; $attempt++) {
    try {
      $all = $script:window.FindAll(
        [System.Windows.Automation.TreeScope]::Descendants,
        $condition
      )
      return @($all)
    } catch {
      if ($attempt -eq 3) { throw }
      Start-Sleep -Milliseconds 700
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
    Start-Sleep -Milliseconds 350
  }
}

function Expand-TopMenu([string]$name) {
  $script:shell.AppActivate($script:process.Id) | Out-Null
  Set-MainForeground
  Start-Sleep -Milliseconds 200
  foreach ($other in @("File", "View", "Help")) {
    if ($other -ne $name) { Collapse-TopMenu $other }
  }
  $item = $null
  for ($attempt = 0; $attempt -lt 5; $attempt++) {
    $item = Get-MenuItems | Where-Object { $_.Current.Name -eq $name } | Select-Object -First 1
    if (-not $item) {
      if ($attempt -eq 4) { throw "menu $name not found" }
      Start-Sleep -Milliseconds 700
      $script:shell.AppActivate($script:process.Id) | Out-Null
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
      Start-Sleep -Milliseconds 600
      break
    } catch {
      if ($attempt -eq 4) { throw }
      Start-Sleep -Milliseconds 800
      $script:shell.AppActivate($script:process.Id) | Out-Null
      $script:window = Get-MainWindow
    }
  }
  $popupCondition = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
    [System.Windows.Automation.ControlType]::MenuItem
  )
  $script:popupItems = @($item.FindAll(
    [System.Windows.Automation.TreeScope]::Descendants,
    $popupCondition
  ))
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
    Start-Sleep -Milliseconds 500
    if ($script:openMenu) { Expand-TopMenu $script:openMenu }
  }
  throw "menu item $name not found"
}

function Close-ActiveDialog {
  Start-Sleep -Milliseconds 700
  $condition = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::ProcessIdProperty,
    $script:process.Id
  )
  $root = [System.Windows.Automation.AutomationElement]::RootElement
  $windows = @($root.FindAll(
    [System.Windows.Automation.TreeScope]::Children,
    $condition
  ) | Where-Object {
    $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Window
  })
  $closed = $false
  foreach ($window in $windows) {
    if ($window.Equals($script:window)) { continue }
    try {
      $pattern = $window.GetCurrentPattern(
        [System.Windows.Automation.WindowPattern]::Pattern
      )
      $pattern.Close()
      $closed = $true
    } catch {}
  }
  if (-not $closed) {
    Set-MainForeground
    [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
  }
  Start-Sleep -Milliseconds 700
  Set-MainForeground
  [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
  Start-Sleep -Milliseconds 300
  $remaining = @($root.FindAll(
    [System.Windows.Automation.TreeScope]::Children,
    $condition
  ) | Where-Object {
    $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Window
  } | Where-Object { -not $_.Equals($script:window) })
  if ($remaining.Count -gt 0) {
    $names = ($remaining | ForEach-Object { $_.Current.Name }) -join ', '
    throw "transient windows did not close: $names"
  }
}

function Wait-TransientWindow {
  $condition = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::ProcessIdProperty,
    $script:process.Id
  )
  $root = [System.Windows.Automation.AutomationElement]::RootElement
  $deadline = (Get-Date).AddSeconds(10)
  do {
    $dialogs = @($root.FindAll(
      [System.Windows.Automation.TreeScope]::Children,
      $condition
    ) | Where-Object {
      $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Window
    } | Where-Object { -not $_.Equals($script:window) })
    if ($dialogs.Count -gt 0) { return $dialogs[0] }
    Start-Sleep -Milliseconds 250
  } while ((Get-Date) -lt $deadline)
  throw "native dialog did not appear"
}

function Test-DialogItem([string]$menu, [string]$item, [string]$shot) {
  Restart-Jotter
  Expand-TopMenu $menu
  Invoke-MenuItem $item
  $dialog = Wait-TransientWindow
  $path = Save-WindowPng $dialog $shot
  Close-ActiveDialog
  $script:results.Add("PASS $menu > $item opened a dialog ($shot)")
}

function Open-AuxWindow([string]$menu, [string]$item, [string]$title, [string]$shot) {
  Restart-Jotter
  Expand-TopMenu $menu
  Invoke-MenuItem $item
  $root = [System.Windows.Automation.AutomationElement]::RootElement
  $condition = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::NameProperty,
    $title
  )
  $deadline = (Get-Date).AddSeconds(10)
  $dialog = $null
  do {
    $dialog = $root.FindFirst([System.Windows.Automation.TreeScope]::Children, $condition)
    if ($dialog) { break }
    Start-Sleep -Milliseconds 250
  } while ((Get-Date) -lt $deadline)
  if (-not $dialog) { throw "$title window did not appear" }
  $path = Save-WindowPng $dialog $shot
  $close = $dialog.GetCurrentPattern([System.Windows.Automation.WindowPattern]::Pattern)
  $close.Close()
  Start-Sleep -Milliseconds 400
  $script:results.Add("PASS $menu > $item opened $title ($shot)")
}

function Wait-MainMenu {
  $deadline = (Get-Date).AddSeconds(20)
  do {
    $names = @((Get-MenuItems).Current.Name)
    if ($names -contains "File" -and $names -contains "View" -and $names -contains "Help") {
      return
    }
    Start-Sleep -Milliseconds 250
  } while ((Get-Date) -lt $deadline)
  throw "native menu bar did not appear"
}

try {
  Start-Jotter
  $script:results.Add("PASS main window appeared")
  Wait-MainMenu
  $script:results.Add("PASS native File/View/Help menu bar appeared")
  Save-WindowPng $script:window "phase1-native-main.png" | Out-Null

  Expand-TopMenu "File"
  $fileItems = @(
    ($script:popupItems | Where-Object { $_.Current.Name -in @(
      "Open...", "Save", "Save As...", "Export HTML...",
      "Export HTML without styles...", "Export PDF...", "Export Image...", "Exit"
    ) }).Current.Name
  )
  $script:results.Add("PASS File menu items: $($fileItems -join ', ')")
  Collapse-TopMenu "File"

  Test-DialogItem "File" "Open..." "phase1-native-open-dialog.png"
  Test-DialogItem "File" "Save" "phase1-native-save-dialog.png"
  Test-DialogItem "File" "Save As..." "phase1-native-save-as-dialog.png"
  Test-DialogItem "File" "Export HTML..." "phase1-native-export-html-dialog.png"
  Test-DialogItem "File" "Export HTML without styles..." "phase1-native-export-plain-dialog.png"
  Test-DialogItem "File" "Export PDF..." "phase1-native-export-pdf-dialog.png"
  Test-DialogItem "File" "Export Image..." "phase1-native-export-image-dialog.png"

  Restart-Jotter
  Expand-TopMenu "View"
  Invoke-MenuItem "Toggle Preview"
  $script:results.Add("PASS View > Toggle Preview invoked")
  Expand-TopMenu "View"
  Invoke-MenuItem "Reload Preview"
  $script:results.Add("PASS View > Reload Preview invoked")

  Open-AuxWindow "View" "Preferences..." "jotter Preferences" "phase1-native-preferences.png"
  Open-AuxWindow "Help" "About jotter" "About jotter" "phase1-native-about.png"

  Restart-Jotter
  Expand-TopMenu "File"
  Invoke-MenuItem "Exit"
  $script:process.WaitForExit(10000) | Out-Null
  if (-not $script:process.HasExited) { throw "jotter did not exit from File > Exit" }
  $script:results.Add("PASS File > Exit closed the app with code $($script:process.ExitCode)")
} catch {
  $script:results.Add("FAIL $($_.Exception.Message)")
  if (-not $script:process.HasExited) { Stop-Process -Id $script:process.Id -Force }
  throw
} finally {
  Stop-Jotter
  $log = Join-Path $EvidenceDir "phase1-native-uia.log"
  $script:results | Set-Content -Path $log
  $script:results | ForEach-Object { Write-Output $_ }
}