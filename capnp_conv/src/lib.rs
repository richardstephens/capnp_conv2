use capnp::traits::Owned;
pub use capnp_conv2_macros::capnp_conv;

mod error;
pub use error::{Error, FieldPath, PathSegment, Result};

pub trait Writable {
    type OwnedType: Owned;

    fn write(&self, builder: <Self::OwnedType as Owned>::Builder<'_>);
}

pub trait Readable
where
    Self: Sized,
{
    type OwnedType: Owned;

    fn read(reader: <Self::OwnedType as Owned>::Reader<'_>) -> Result<Self>;
}

pub trait RemoteEnum<T> {
    fn to_capnp_enum(&self) -> T;
}

/// Writes a Rust value of type `T` to a Cap'n Proto builder for this adapter's wire type.
pub trait WritableAs<T: ?Sized> {
    type OwnedType: Owned;

    fn write_as(value: &T, builder: <Self::OwnedType as Owned>::Builder<'_>);
}

/// Reads a Rust value of type `T` from a Cap'n Proto reader for this adapter's wire type.
pub trait ReadableAs<T> {
    type OwnedType: Owned;

    fn read_as(reader: <Self::OwnedType as Owned>::Reader<'_>) -> Result<T>;
}

/// Adapter that converts between a [`Readable`]/[`Writable`] wire type `W` and a Rust
/// type `T` using `TryFrom<W>` (including infallible `From<W>`) on read and
/// `for<'a> From<&'a T>` on write.
pub struct Via<W>(core::marker::PhantomData<fn() -> W>);

impl<W, T> ReadableAs<T> for Via<W>
where
    W: Readable,
    T: TryFrom<W>,
    T::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    type OwnedType = W::OwnedType;

    fn read_as(reader: <Self::OwnedType as Owned>::Reader<'_>) -> Result<T> {
        let wire = W::read(reader)?;
        T::try_from(wire).map_err(Error::conversion)
    }
}

impl<W, T: ?Sized> WritableAs<T> for Via<W>
where
    W: Writable + for<'a> From<&'a T>,
{
    type OwnedType = W::OwnedType;

    fn write_as(value: &T, builder: <Self::OwnedType as Owned>::Builder<'_>) {
        W::from(value).write(builder);
    }
}
