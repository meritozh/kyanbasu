//! Document model and editor commands.

pub fn default_document_name() -> &'static str {
    "Untitled"
}

#[test]
fn new_document_has_a_name() {
    assert!(!default_document_name().is_empty());
}
