use std::fmt;

pub type Result<T> = core::result::Result<T, Error>;

/// Error returned by [`Readable::read`](crate::Readable::read) and generated `TryFrom<Reader>` impls.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// A capnp reader call failed
    #[error("while reading {path}: {source}")]
    Capnp {
        path: FieldPath,
        #[source]
        source: capnp::Error,
    },
    /// A [`ReadableAs`](crate::ReadableAs) adapter failed to convert a decoded wire value
    /// into its target Rust type.
    #[error("while reading {path}: {source}")]
    Conversion {
        path: FieldPath,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
}

impl Error {
    /// Creates an [`Error::Conversion`] with an empty path.
    pub fn conversion(source: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Self {
        Self::Conversion {
            path: FieldPath::default(),
            source: source.into(),
        }
    }

    /// Path to the field
    #[must_use]
    pub fn path(&self) -> &FieldPath {
        match self {
            Self::Capnp { path, .. } | Self::Conversion { path, .. } => path,
        }
    }

    /// Adds `segment` to the start of the error's path
    #[must_use]
    pub fn prepend_segment(mut self, segment: PathSegment) -> Self {
        match &mut self {
            Self::Capnp { path, .. } | Self::Conversion { path, .. } => path.0.insert(0, segment),
        }
        self
    }
}

impl From<capnp::Error> for Error {
    fn from(source: capnp::Error) -> Self {
        Self::Capnp {
            path: FieldPath::default(),
            source,
        }
    }
}

impl From<capnp::NotInSchema> for Error {
    fn from(source: capnp::NotInSchema) -> Self {
        Self::from(capnp::Error::from(source))
    }
}

impl From<core::str::Utf8Error> for Error {
    fn from(source: core::str::Utf8Error) -> Self {
        Self::from(capnp::Error::from(source))
    }
}

impl TryFrom<Error> for capnp::Error {
    type Error = Error;

    fn try_from(err: Error) -> std::result::Result<Self, Self::Error> {
        match err {
            Error::Capnp { path, mut source } => {
                if source.extra().is_empty() {
                    write!(source, "while reading {path}");
                } else {
                    write!(source, " (while reading {path})");
                }
                Ok(source)
            }
            other => Err(other),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PathSegment {
    Field(&'static str),
    Variant(&'static str),
    Index(u32),
    Discriminant,
}

/// Path to the failure in the Rust type hierarchy
///
/// # Formatting
///
/// Written as a dotted form i.e. `items[3].inner.<discriminant>`.
/// An empty path displays as `<root>`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FieldPath(Vec<PathSegment>);

impl FieldPath {
    #[must_use]
    pub fn segments(&self) -> &[PathSegment] {
        &self.0
    }
}

impl fmt::Display for FieldPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            return f.write_str("<root>");
        }
        for (i, segment) in self.0.iter().enumerate() {
            let name = match segment {
                PathSegment::Field(name) | PathSegment::Variant(name) => name,
                PathSegment::Index(idx) => {
                    write!(f, "[{idx}]")?;
                    continue;
                }
                PathSegment::Discriminant => "<discriminant>",
            };
            if i > 0 {
                f.write_str(".")?;
            }
            f.write_str(name)?;
        }
        Ok(())
    }
}
