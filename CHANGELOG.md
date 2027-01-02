# Changelog

## 0.7

### 0.7.0 (draft)

- **Breaking:** `Readable::read` and the generated `TryFrom<Reader>` now return
  `capnp_conv2::Error` instead of `capnp::Error`.  The new type captures the path
  in the rust type hierarchy where the error occurred. Hand-written `Readable`
  impls must change their return type to `capnp_conv2::Result<Self>`.
- Support for inline conversions with `#[capnp_conv(via = "...")]` / `#[capnp_conv(as = "...")]`

## 0.6

### 0.6.0

 - Bump capnp and capnpc to 0.28

## 0.5

### 0.5.1

- Fix dependency versions in released 

### 0.5.0

- Add a `capnp_conv2_codegen_req` crate for working with `CodeGeneratorRequest` messages.
- Add support for self-referential types, by supporting `Box<T>` and `Arc<T>` fields and
  enum variants
- Fix `#[capnp_conv(name = "...")]` so that it works with capnp fields with a name that
  conflicts with a rust reserved word
- Bump capnp and capnpc to 0.27, which required adding a `'static` bound on generated
  `Readable`, `Writable`, and `TryFrom` impls
- Support omitting unit type (`Val1` instead of `Val1(())`) to represent `Void` union
  members in enums

## 0.4

### 0.4.0

- Forked from [capnp_conv](https://github.com/aikalant/capnp_conv) by @aikalant,
  renamed crates to `capnp_conv2` and `capnp_conv2_macros`.
- Update capnp and capnpc to 0.25.

## 0.3

### 0.3.1

- Update to capnp to 0.19 (@rschulman)
- Update heck to 0.5
- gitignored Cargo.lock
- Made readme global
- Removed unecessary `reborrow()` calls in `readable` trait codegen.
