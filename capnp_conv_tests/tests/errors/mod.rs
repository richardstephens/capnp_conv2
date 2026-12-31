#[allow(unused, clippy::all, clippy::pedantic)]
#[rustfmt::skip]
mod errors_capnp;
mod errors_rust;

use capnp::{message::TypedBuilder, ErrorKind, NotInSchema};
use capnp_conv2::{Error, PathSegment, Readable, Writable};
use errors_rust::{InnerV2, InnerV2Union, NestedV2, Outer, OuterV2};

use self::errors_capnp::{outer, outer_v2, KindV2};

fn valid_inner() -> InnerV2 {
    InnerV2 {
        kind: KindV2::K1,
        which: InnerV2Union::A,
    }
}

fn valid_outer() -> OuterV2 {
    OuterV2 {
        items: vec![valid_inner(), valid_inner()],
        inner: valid_inner(),
        text: b"hello\0".to_vec(),
        nested_lists: vec![vec![], vec![NestedV2 { kind: KindV2::K0 }]],
    }
}

/// Writes `input` as `OuterV2` and reads it back as `Outer`.
fn read_as_v1(input: &OuterV2) -> Result<Outer, Error> {
    let mut builder = TypedBuilder::<outer_v2::Owned>::new_default();
    input.write(builder.init_root());
    let reader = builder
        .borrow_inner()
        .get_root_as_reader::<outer::Reader>()
        .unwrap();
    Outer::read(reader)
}

fn expect_capnp_error(err: Error) -> (Vec<PathSegment>, capnp::Error) {
    match err {
        Error::Capnp { path, source } => (path.segments().to_vec(), source),
        #[allow(unreachable_patterns)]
        other => panic!("unexpected error variant: {other:?}"),
    }
}

#[test]
fn valid_message_reads() {
    read_as_v1(&valid_outer()).unwrap();
}

#[test]
fn enum_value_in_list_item() {
    let mut input = valid_outer();
    input.items[1].kind = KindV2::K2;

    let err = read_as_v1(&input).unwrap_err();
    assert_eq!(err.path().to_string(), "items[1].kind");
    let display = err.to_string();

    let (path, source) = expect_capnp_error(err);
    assert_eq!(display, format!("while reading items[1].kind: {source}"));
    assert_eq!(
        path,
        vec![
            PathSegment::Field("items"),
            PathSegment::Index(1),
            PathSegment::Field("kind"),
        ]
    );
    assert_eq!(
        source.kind,
        ErrorKind::EnumValueOrUnionDiscriminantNotPresent(NotInSchema(2))
    );
}

#[test]
fn union_discriminant() {
    let mut input = valid_outer();
    input.inner.which = InnerV2Union::C;

    let err = read_as_v1(&input).unwrap_err();
    assert_eq!(err.path().to_string(), "inner.which.<discriminant>");
    let (path, _) = expect_capnp_error(err);
    assert_eq!(
        path,
        vec![
            PathSegment::Field("inner"),
            PathSegment::Field("which"),
            PathSegment::Discriminant,
        ]
    );
}

#[test]
fn enum_value_inside_union_variant() {
    let mut input = valid_outer();
    input.inner.which = InnerV2Union::Nested(NestedV2 { kind: KindV2::K2 });

    let err = read_as_v1(&input).unwrap_err();
    assert_eq!(err.path().to_string(), "inner.which.Nested.kind");
    let (path, _) = expect_capnp_error(err);
    assert_eq!(
        path,
        vec![
            PathSegment::Field("inner"),
            PathSegment::Field("which"),
            PathSegment::Variant("Nested"),
            PathSegment::Field("kind"),
        ]
    );
}

#[test]
fn invalid_utf8_text() {
    let mut input = valid_outer();
    input.text = vec![0xff, 0xfe, 0];

    let err = read_as_v1(&input).unwrap_err();
    assert_eq!(err.path().to_string(), "text");
    let (_, source) = expect_capnp_error(err);
    assert!(
        matches!(source.kind, ErrorKind::TextContainsNonUtf8Data(_)),
        "{source:?}"
    );
}

#[test]
fn nested_list_index() {
    let mut input = valid_outer();
    input.nested_lists[1].push(NestedV2 { kind: KindV2::K2 });

    let err = read_as_v1(&input).unwrap_err();
    assert_eq!(err.path().to_string(), "nested_lists[1][1].kind");
}

#[test]
fn converts_to_capnp_error() {
    let mut input = valid_outer();
    input.items[0].kind = KindV2::K2;

    let err: capnp::Error = read_as_v1(&input).unwrap_err().try_into().unwrap();
    assert_eq!(
        err.kind,
        ErrorKind::EnumValueOrUnionDiscriminantNotPresent(NotInSchema(2))
    );
    assert_eq!(err.extra(), "while reading items[0].kind");
}

#[test]
fn try_from_capnp_error_preserves_extra_and_details() {
    let mut source = capnp::Error::failed("boom".to_owned());
    source.set_detail(0xdead_beef, b"payload".to_vec());

    let wrapped = Error::from(source).prepend_segment(PathSegment::Field("inner"));
    let converted: capnp::Error = wrapped.try_into().unwrap();

    assert_eq!(converted.kind, ErrorKind::Failed);
    assert_eq!(converted.extra(), "boom (while reading inner)");
    assert_eq!(converted.get_detail(0xdead_beef), Some(&b"payload"[..]));
}

#[test]
fn error_without_path_displays_root() {
    let err = Error::from(capnp::Error::failed("boom".to_owned()));
    assert_eq!(err.path().to_string(), "<root>");
    assert_eq!(err.to_string(), "while reading <root>: Failed: boom");
}
