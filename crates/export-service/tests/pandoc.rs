use jotter_document_core::Document;
use jotter_export_service::{
    PandocFormat, PandocOptions, export_pandoc, pandoc_executable, pandoc_version,
};

#[test]
fn pandoc_discovery_is_explicit_and_versioned() {
    let executable = pandoc_executable();
    if let Some(path) = executable {
        assert!(path.is_file());
        assert!(pandoc_version().is_some());
    } else {
        assert!(pandoc_version().is_none());
    }
}

#[test]
fn pandoc_formats_require_the_feature_flag() {
    let document = Document::from_utf8("# Pandoc\n\nSynthetic **document**.\n");
    let result = export_pandoc(&document, PandocFormat::Docx, &PandocOptions::default());

    #[cfg(not(feature = "pandoc"))]
    {
        let error = result.unwrap_err().to_string();
        assert!(error.contains("disabled"));
    }

    #[cfg(feature = "pandoc")]
    {
        if pandoc_executable().is_none() {
            let error = result.unwrap_err().to_string();
            assert!(error.contains("not found"));
        } else {
            let output = result.unwrap();
            assert!(!output.bytes.is_empty());
            assert_eq!(output.executable, pandoc_executable().unwrap());
        }
    }
}

#[test]
fn pandoc_formats_have_stable_extensions() {
    assert_eq!(PandocFormat::Docx.extension(), "docx");
    assert_eq!(PandocFormat::Rtf.extension(), "rtf");
    assert_eq!(PandocFormat::Latex.extension(), "tex");
}