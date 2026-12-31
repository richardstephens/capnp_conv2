use capnp_conv2::capnp_conv;

use super::errors_capnp::{inner, inner_v2, nested, nested_v2, outer, outer_v2, Kind, KindV2};

#[capnp_conv(nested)]
#[derive(Debug, Clone, PartialEq)]
pub struct Nested {
    #[capnp_conv(type = "enum")]
    pub kind: Kind,
}

#[capnp_conv(inner)]
#[derive(Debug, Clone, PartialEq)]
pub struct Inner {
    #[capnp_conv(type = "enum")]
    pub kind: Kind,
    #[capnp_conv(type = "unnamed_union")]
    pub which: InnerUnion,
}

#[capnp_conv(inner)]
#[derive(Debug, Clone, PartialEq)]
pub enum InnerUnion {
    A,
    Nested(Nested),
}

#[capnp_conv(outer)]
#[derive(Debug, Clone, PartialEq)]
pub struct Outer {
    pub items: Vec<Inner>,
    pub inner: Inner,
    pub text: String,
    pub nested_lists: Vec<Vec<Nested>>,
}

#[capnp_conv(nested_v2)]
#[derive(Debug, Clone, PartialEq)]
pub struct NestedV2 {
    #[capnp_conv(type = "enum")]
    pub kind: KindV2,
}

#[capnp_conv(inner_v2)]
#[derive(Debug, Clone, PartialEq)]
pub struct InnerV2 {
    #[capnp_conv(type = "enum")]
    pub kind: KindV2,
    #[capnp_conv(type = "unnamed_union")]
    pub which: InnerV2Union,
}

#[capnp_conv(inner_v2)]
#[derive(Debug, Clone, PartialEq)]
pub enum InnerV2Union {
    A,
    Nested(NestedV2),
    C,
}

#[capnp_conv(outer_v2)]
#[derive(Debug, Clone, PartialEq)]
pub struct OuterV2 {
    pub items: Vec<InnerV2>,
    pub inner: InnerV2,
    #[capnp_conv(type = "data")]
    pub text: Vec<u8>,
    pub nested_lists: Vec<Vec<NestedV2>>,
}
