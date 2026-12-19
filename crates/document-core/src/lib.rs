//! Byte-preserving Markdown document core for jotter.
//!
//! The canonical representation is the original UTF-8 source. Parsing records
//! exact byte spans; serialization of an untouched document returns the
//! original bytes.