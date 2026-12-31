use std::{net::Ipv4Addr, sync::Arc};

use capnp_conv2::{capnp_conv, Error, Readable, ReadableAs, Result, Via, Writable, WritableAs};

use super::convert_capnp::{
    fallible_holder, holder, ip_v4, opt_string, prefix_len, raw_bytes, struct_union_holder,
    union_holder, via_holder,
};

pub struct OptString;

impl ReadableAs<Option<String>> for OptString {
    type OwnedType = opt_string::Owned;

    fn read_as(reader: opt_string::Reader<'_>) -> Result<Option<String>> {
        if reader.get_present() {
            Ok(Some(reader.get_value()?.to_string()?))
        } else {
            Ok(None)
        }
    }
}

impl WritableAs<Option<String>> for OptString {
    type OwnedType = opt_string::Owned;

    fn write_as(value: &Option<String>, mut builder: opt_string::Builder<'_>) {
        match value {
            Some(s) => {
                builder.set_present(true);
                builder.set_value(s.as_str());
            }
            None => {
                builder.set_present(false);
                builder.set_value("");
            }
        }
    }
}

#[capnp_conv(ip_v4)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IpV4 {
    pub octet1: u8,
    pub octet2: u8,
    pub octet3: u8,
    pub octet4: u8,
}

impl ReadableAs<Ipv4Addr> for IpV4 {
    type OwnedType = ip_v4::Owned;

    fn read_as(reader: ip_v4::Reader<'_>) -> Result<Ipv4Addr> {
        let ip = Self::read(reader)?;
        Ok(Ipv4Addr::new(ip.octet1, ip.octet2, ip.octet3, ip.octet4))
    }
}

impl WritableAs<Ipv4Addr> for IpV4 {
    type OwnedType = ip_v4::Owned;

    fn write_as(value: &Ipv4Addr, builder: ip_v4::Builder<'_>) {
        let [octet1, octet2, octet3, octet4] = value.octets();
        Self {
            octet1,
            octet2,
            octet3,
            octet4,
        }
        .write(builder);
    }
}

impl ReadableAs<[u8; 4]> for IpV4 {
    type OwnedType = ip_v4::Owned;

    fn read_as(reader: ip_v4::Reader<'_>) -> Result<[u8; 4]> {
        let ip = Self::read(reader)?;
        Ok([ip.octet1, ip.octet2, ip.octet3, ip.octet4])
    }
}

impl WritableAs<[u8; 4]> for IpV4 {
    type OwnedType = ip_v4::Owned;

    fn write_as(value: &[u8; 4], builder: ip_v4::Builder<'_>) {
        Self {
            octet1: value[0],
            octet2: value[1],
            octet3: value[2],
            octet4: value[3],
        }
        .write(builder);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValidPrefix(pub u8);

pub struct PrefixLen;

impl ReadableAs<ValidPrefix> for PrefixLen {
    type OwnedType = prefix_len::Owned;

    fn read_as(reader: prefix_len::Reader<'_>) -> Result<ValidPrefix> {
        let v = reader.get_value();
        if v <= 32 {
            Ok(ValidPrefix(v))
        } else {
            Err(Error::conversion(format!("invalid prefix length: {v}")))
        }
    }
}

impl WritableAs<ValidPrefix> for PrefixLen {
    type OwnedType = prefix_len::Owned;

    fn write_as(value: &ValidPrefix, mut builder: prefix_len::Builder<'_>) {
        builder.set_value(value.0);
    }
}

pub struct RawBytes;

impl ReadableAs<Vec<u8>> for RawBytes {
    type OwnedType = raw_bytes::Owned;

    fn read_as(reader: raw_bytes::Reader<'_>) -> Result<Vec<u8>> {
        Ok(reader.get_bytes()?.to_owned())
    }
}

impl WritableAs<Vec<u8>> for RawBytes {
    type OwnedType = raw_bytes::Owned;

    fn write_as(value: &Vec<u8>, mut builder: raw_bytes::Builder<'_>) {
        builder.set_bytes(value);
    }
}

fn default_ip() -> Ipv4Addr {
    Ipv4Addr::LOCALHOST
}

#[capnp_conv(holder)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Holder {
    #[capnp_conv(as = "OptString")]
    pub opt_str: Option<String>,
    #[capnp_conv(as = "Option<IpV4>")]
    pub opt_ip: Option<Ipv4Addr>,
    #[capnp_conv(as = "Vec<OptString>")]
    pub opt_str_list: Vec<Option<String>>,
    #[capnp_conv(as = "Vec<Vec<IpV4>>")]
    pub nested_ips: Vec<Vec<Ipv4Addr>>,
    #[capnp_conv(as = "IpV4")]
    pub ip_bytes: [u8; 4],
    #[capnp_conv(as = "RawBytes")]
    pub raw: Vec<u8>,
    #[capnp_conv(as = "Box<IpV4>")]
    pub boxed_ip: Box<Ipv4Addr>,
    #[capnp_conv(as = "Arc<OptString>")]
    pub arced_opt: Arc<Option<String>>,
    #[capnp_conv(name = "renamedWire", as = "OptString")]
    pub custom_name: Option<String>,
    #[capnp_conv(skip_read, as = "OptString")]
    pub skipped_read: Option<String>,
    #[capnp_conv(skip_write, as = "OptString")]
    pub skipped_write: Option<String>,
    #[capnp_conv(skip_read, default = "default_ip", as = "IpV4")]
    pub default_read: Ipv4Addr,
}

#[capnp_conv(union_holder)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnionHolder {
    #[capnp_conv(as = "OptString")]
    OptStr(Option<String>),
    #[capnp_conv(as = "Box<IpV4>")]
    BoxedIp(Box<Ipv4Addr>),
    #[capnp_conv(as = "Arc<OptString>")]
    ArcedOpt(Arc<Option<String>>),
    #[capnp_conv(as = "PrefixLen")]
    Prefix(ValidPrefix),
}

#[capnp_conv(struct_union_holder)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructUnionHolder {
    #[capnp_conv(union_variant, as = "Option<OptString>")]
    pub opt_str: Option<Option<String>>,
    #[capnp_conv(union_variant, as = "Option<IpV4>")]
    pub ip: Option<Ipv4Addr>,
}

#[capnp_conv(fallible_holder)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FallibleHolder {
    #[capnp_conv(as = "PrefixLen")]
    pub prefix: ValidPrefix,
    #[capnp_conv(as = "Vec<PrefixLen>")]
    pub prefixes: Vec<ValidPrefix>,
    #[capnp_conv(type = "union")]
    pub which: FallibleWhich,
}

#[capnp_conv(fallible_holder::which)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FallibleWhich {
    Ok(()),
    #[capnp_conv(as = "PrefixLen")]
    Prefix(ValidPrefix),
}

impl From<IpV4> for Ipv4Addr {
    fn from(ip: IpV4) -> Self {
        Ipv4Addr::new(ip.octet1, ip.octet2, ip.octet3, ip.octet4)
    }
}

impl From<&Ipv4Addr> for IpV4 {
    fn from(ip: &Ipv4Addr) -> Self {
        let [octet1, octet2, octet3, octet4] = ip.octets();
        Self {
            octet1,
            octet2,
            octet3,
            octet4,
        }
    }
}

#[capnp_conv(prefix_len)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrefixLenWire {
    pub value: u8,
}

impl TryFrom<PrefixLenWire> for ValidPrefix {
    type Error = String;

    fn try_from(wire: PrefixLenWire) -> std::result::Result<Self, Self::Error> {
        if wire.value <= 32 {
            Ok(ValidPrefix(wire.value))
        } else {
            Err(format!("invalid prefix length: {}", wire.value))
        }
    }
}

impl From<&ValidPrefix> for PrefixLenWire {
    fn from(prefix: &ValidPrefix) -> Self {
        Self { value: prefix.0 }
    }
}

#[capnp_conv(via_holder)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViaHolder {
    #[capnp_conv(as = "Via<IpV4>")]
    pub ip: Ipv4Addr,
    #[capnp_conv(as = "Option<Via<IpV4>>")]
    pub opt_ip: Option<Ipv4Addr>,
    #[capnp_conv(as = "Vec<Via<PrefixLenWire>>")]
    pub prefixes: Vec<ValidPrefix>,
}

pub mod via_shortcut {
    use std::net::Ipv4Addr;

    use capnp_conv2::capnp_conv;

    use super::{
        super::convert_capnp::{fallible_holder, via_holder},
        IpV4, PrefixLenWire, ValidPrefix,
    };

    #[capnp_conv(via_holder)]
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ViaShortcutHolder {
        #[capnp_conv(via = "IpV4")]
        pub ip: Ipv4Addr,
        #[capnp_conv(via = "Option<IpV4>")]
        pub opt_ip: Option<Ipv4Addr>,
        #[capnp_conv(via = "Vec<PrefixLenWire>")]
        pub prefixes: Vec<ValidPrefix>,
    }

    #[capnp_conv(fallible_holder::which)]
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum ViaShortcutWhich {
        Ok(()),
        #[capnp_conv(via = "PrefixLenWire")]
        Prefix(ValidPrefix),
    }
}
