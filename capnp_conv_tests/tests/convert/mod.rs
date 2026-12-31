#[allow(unused, clippy::all, clippy::pedantic)]
#[rustfmt::skip]
mod convert_capnp;
mod convert_rust;

use std::{net::Ipv4Addr, sync::Arc};

use capnp::message::TypedBuilder;
use capnp_conv2::{Error, PathSegment, Readable, Writable};

use self::{
    convert_capnp::{fallible_holder, holder, opt_string, via_holder},
    convert_rust::{
        via_shortcut::{ViaShortcutHolder, ViaShortcutWhich},
        FallibleHolder, FallibleWhich, Holder, StructUnionHolder, UnionHolder, ValidPrefix,
        ViaHolder,
    },
};
use crate::assert_identical;

#[test]
fn struct_fields_roundtrip() {
    let input = Holder {
        opt_str: Some("hello".to_owned()),
        opt_ip: Some(Ipv4Addr::new(10, 0, 0, 1)),
        opt_str_list: vec![None, Some("a".to_owned()), Some("b".to_owned())],
        nested_ips: vec![
            vec![],
            vec![Ipv4Addr::new(192, 168, 1, 1), Ipv4Addr::new(192, 168, 1, 2)],
        ],
        ip_bytes: [172, 16, 0, 5],
        raw: vec![1, 2, 3, 4],
        boxed_ip: Box::new(Ipv4Addr::new(127, 0, 0, 1)),
        arced_opt: Arc::new(Some("shared".to_owned())),
        custom_name: Some("renamed".to_owned()),
        skipped_read: Some("written-not-read".to_owned()),
        skipped_write: Some("not-written".to_owned()),
        default_read: Ipv4Addr::new(8, 8, 8, 8),
    };

    let mut builder = TypedBuilder::<holder::Owned>::new_default();
    input.write(builder.init_root());
    let reader = builder.get_root_as_reader().unwrap();

    assert!(reader.get_skipped_read().unwrap().get_present());
    assert_eq!(
        reader.get_skipped_read().unwrap().get_value().unwrap(),
        "written-not-read"
    );
    assert!(!reader.has_skipped_write());

    let output = Holder::read(reader).unwrap();
    assert_eq!(
        output,
        Holder {
            skipped_read: None,
            skipped_write: None,
            default_read: Ipv4Addr::LOCALHOST,
            ..input
        }
    );
}

#[test]
fn optional_pointer_and_none_opt_string() {
    let input = Holder {
        opt_str: None,
        opt_ip: None,
        opt_str_list: vec![None],
        nested_ips: vec![],
        ip_bytes: [0, 0, 0, 0],
        raw: vec![],
        boxed_ip: Box::new(Ipv4Addr::UNSPECIFIED),
        arced_opt: Arc::new(None),
        custom_name: None,
        skipped_read: None,
        skipped_write: None,
        default_read: Ipv4Addr::LOCALHOST,
    };

    let mut builder = TypedBuilder::<holder::Owned>::new_default();
    input.write(builder.init_root());
    let reader = builder.get_root_as_reader().unwrap();

    assert!(reader.has_opt_str());
    assert!(!reader.get_opt_str().unwrap().get_present());
    assert!(!reader.has_opt_ip());

    let output = Holder::read(reader).unwrap();
    assert_eq!(output, input);
}

#[test]
fn opt_string_none_skips_reading_value() {
    let mut builder = TypedBuilder::<opt_string::Owned>::new_default();
    {
        let mut root = builder.init_root();
        root.set_present(false);
    }
    let reader = builder.get_root_as_reader().unwrap();
    let val = <convert_rust::OptString as capnp_conv2::ReadableAs<Option<String>>>::read_as(reader)
        .unwrap();
    assert_eq!(val, None);
}

#[test]
fn union_enum_variants_roundtrip() {
    for variant in [
        UnionHolder::OptStr(None),
        UnionHolder::OptStr(Some("in-union".to_owned())),
        UnionHolder::BoxedIp(Box::new(Ipv4Addr::new(10, 20, 30, 40))),
        UnionHolder::ArcedOpt(Arc::new(Some("arced".to_owned()))),
        UnionHolder::ArcedOpt(Arc::new(None)),
        UnionHolder::Prefix(ValidPrefix(24)),
    ] {
        assert_identical(&variant);
    }
}

#[test]
fn struct_union_variants_roundtrip() {
    for value in [
        StructUnionHolder {
            opt_str: Some(None),
            ip: None,
        },
        StructUnionHolder {
            opt_str: Some(Some("present".to_owned())),
            ip: None,
        },
        StructUnionHolder {
            opt_str: None,
            ip: Some(Ipv4Addr::new(1, 2, 3, 4)),
        },
    ] {
        assert_identical(&value);
    }
}

fn expect_conversion_error(err: Error) -> (Vec<PathSegment>, String) {
    match err {
        Error::Conversion { path, source } => (path.segments().to_vec(), source.to_string()),
        #[allow(unreachable_patterns)]
        other => panic!("expected Conversion error, got {other:?}"),
    }
}

#[test]
fn conversion_error_records_field_path() {
    let mut builder = TypedBuilder::<fallible_holder::Owned>::new_default();
    {
        let mut root = builder.init_root();
        root.reborrow().init_prefix().set_value(40);
        root.reborrow().init_prefixes(0);
        root.init_which().set_ok(());
    }
    let err = FallibleHolder::read(builder.get_root_as_reader().unwrap()).unwrap_err();
    assert_eq!(err.path().to_string(), "prefix");
    assert_eq!(
        err.to_string(),
        "while reading prefix: invalid prefix length: 40"
    );

    let (segments, msg) = expect_conversion_error(err);
    assert_eq!(segments, vec![PathSegment::Field("prefix")]);
    assert_eq!(msg, "invalid prefix length: 40");
}

#[test]
fn conversion_error_in_list_item_records_index() {
    let mut builder = TypedBuilder::<fallible_holder::Owned>::new_default();
    {
        let mut root = builder.init_root();
        root.reborrow().init_prefix().set_value(24);
        {
            let mut list = root.reborrow().init_prefixes(2);
            list.reborrow().get(0).set_value(16);
            list.reborrow().get(1).set_value(33);
        }
        root.init_which().set_ok(());
    }
    let err = FallibleHolder::read(builder.get_root_as_reader().unwrap()).unwrap_err();
    assert_eq!(err.path().to_string(), "prefixes[1]");

    let (segments, _) = expect_conversion_error(err);
    assert_eq!(
        segments,
        vec![PathSegment::Field("prefixes"), PathSegment::Index(1)]
    );
}

#[test]
fn conversion_error_in_union_variant_records_variant_and_rejects_capnp_try_from() {
    let mut builder = TypedBuilder::<fallible_holder::Owned>::new_default();
    {
        let mut root = builder.init_root();
        root.reborrow().init_prefix().set_value(24);
        root.reborrow().init_prefixes(0);
        root.init_which().init_prefix().set_value(99);
    }
    let err = FallibleHolder::read(builder.get_root_as_reader().unwrap()).unwrap_err();
    assert_eq!(err.path().to_string(), "which.Prefix");

    let returned = capnp::Error::try_from(err).unwrap_err();
    assert_eq!(returned.path().to_string(), "which.Prefix");
    let (segments, msg) = expect_conversion_error(returned);
    assert_eq!(
        segments,
        vec![PathSegment::Field("which"), PathSegment::Variant("Prefix")]
    );
    assert_eq!(msg, "invalid prefix length: 99");
}

#[test]
fn valid_fallible_holder_roundtrips() {
    assert_identical(&FallibleHolder {
        prefix: ValidPrefix(24),
        prefixes: vec![ValidPrefix(0), ValidPrefix(32)],
        which: FallibleWhich::Prefix(ValidPrefix(8)),
    });
}

#[test]
fn via_adapter_roundtrips() {
    for value in [
        ViaHolder {
            ip: Ipv4Addr::new(10, 0, 0, 1),
            opt_ip: Some(Ipv4Addr::new(192, 168, 1, 1)),
            prefixes: vec![ValidPrefix(8), ValidPrefix(24)],
        },
        ViaHolder {
            ip: Ipv4Addr::LOCALHOST,
            opt_ip: None,
            prefixes: vec![],
        },
    ] {
        assert_identical(&value);
    }
}

#[test]
fn via_adapter_conversion_error_records_path() {
    let mut builder = TypedBuilder::<via_holder::Owned>::new_default();
    {
        let mut root = builder.init_root();
        root.reborrow().init_ip().set_octet1(10);
        let mut list = root.init_prefixes(2);
        list.reborrow().get(0).set_value(24);
        list.reborrow().get(1).set_value(42);
    }
    let err = ViaHolder::read(builder.get_root_as_reader().unwrap()).unwrap_err();
    assert_eq!(err.path().to_string(), "prefixes[1]");

    let (segments, msg) = expect_conversion_error(err);
    assert_eq!(
        segments,
        vec![PathSegment::Field("prefixes"), PathSegment::Index(1)]
    );
    assert_eq!(msg, "invalid prefix length: 42");
}

#[test]
fn via_shortcut_roundtrips_without_importing_via() {
    for value in [
        ViaShortcutHolder {
            ip: Ipv4Addr::new(10, 0, 0, 1),
            opt_ip: Some(Ipv4Addr::new(192, 168, 1, 1)),
            prefixes: vec![ValidPrefix(8), ValidPrefix(24)],
        },
        ViaShortcutHolder {
            ip: Ipv4Addr::LOCALHOST,
            opt_ip: None,
            prefixes: vec![],
        },
    ] {
        assert_identical(&value);
    }

    assert_identical(&ViaShortcutWhich::Ok(()));
    assert_identical(&ViaShortcutWhich::Prefix(ValidPrefix(16)));
}

#[test]
fn via_shortcut_conversion_error_records_path() {
    let mut builder = TypedBuilder::<via_holder::Owned>::new_default();
    {
        let mut root = builder.init_root();
        root.reborrow().init_ip().set_octet1(10);
        let mut list = root.init_prefixes(1);
        list.reborrow().get(0).set_value(42);
    }
    let err = ViaShortcutHolder::read(builder.get_root_as_reader().unwrap()).unwrap_err();
    assert_eq!(err.path().to_string(), "prefixes[0]");

    let (segments, msg) = expect_conversion_error(err);
    assert_eq!(
        segments,
        vec![PathSegment::Field("prefixes"), PathSegment::Index(0)]
    );
    assert_eq!(msg, "invalid prefix length: 42");
}
