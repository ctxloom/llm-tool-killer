//! The marks the reader gives keys and values.

use super::{parse, Lines, Shape};

const TEXT: &str = "a: 1\nlist:\n  - x: y\n    z: |\n      one\n      two\n  - w\n";

#[test]
fn test_keys_and_values_are_marked_at_their_own_line_and_column() {
    let root = parse(TEXT).expect("reads").expect("a document");
    let a = root.get("a").expect("a");
    assert_eq!((a.key_mark.line, a.key_mark.column), (1, 1));
    assert_eq!((a.value.mark.line, a.value.mark.column), (1, 4));
    let list = root.get("list").expect("list");
    assert_eq!(list.value.items().len(), 2);
    let first = &list.value.items()[0];
    assert_eq!((first.mark.line, first.mark.column), (3, 5));
    let z = first.get("z").expect("z");
    assert_eq!((z.key_mark.line, z.key_mark.column), (4, 5));
}

#[test]
fn test_a_node_ends_where_its_last_descendant_does() {
    let root = parse(TEXT).expect("reads").expect("a document");
    let lines = Lines::of(TEXT);
    let first = &root.get("list").expect("list").value.items()[0];
    assert_eq!(lines.last_line_before(first.end()), 6);
    let second = &root.get("list").expect("list").value.items()[1];
    assert!(matches!(second.shape, Shape::Scalar));
    assert_eq!(lines.last_line_before(second.end()), 7);
}

#[test]
fn test_an_empty_or_comment_only_document_has_no_tree() {
    assert!(parse("").expect("reads").is_none());
    assert!(parse("# nothing\n").expect("reads").is_none());
}

#[test]
fn test_lines_are_counted_from_one() {
    let lines = Lines::of("ab\ncd\n");
    assert_eq!(
        (lines.line_of(0), lines.line_of(2), lines.line_of(3)),
        (1, 1, 2)
    );
}
