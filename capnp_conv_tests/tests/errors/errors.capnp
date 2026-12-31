@0xe629e9d71866f99e;

# The V2 types below have the same layout as their V1 counterparts but with an extra
# enum value, union member, or a Data field where V1 has Text. Writing V2 and reading
# V1 produces values that V1 rejects, at a known location.

enum Kind {
  k0 @0;
  k1 @1;
}

struct Nested {
  kind @0 :Kind;
}

struct Inner {
  kind @0 :Kind;
  union {
    a @1 :Void;
    nested @2 :Nested;
  }
}

struct Outer {
  items @0 :List(Inner);
  inner @1 :Inner;
  text @2 :Text;
  nestedLists @3 :List(List(Nested));
}

enum KindV2 {
  k0 @0;
  k1 @1;
  k2 @2;
}

struct NestedV2 {
  kind @0 :KindV2;
}

struct InnerV2 {
  kind @0 :KindV2;
  union {
    a @1 :Void;
    nested @2 :NestedV2;
    c @3 :Void;
  }
}

struct OuterV2 {
  items @0 :List(InnerV2);
  inner @1 :InnerV2;
  text @2 :Data;
  nestedLists @3 :List(List(NestedV2));
}
