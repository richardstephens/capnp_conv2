@0xb7d4e2194f03c815;

struct OptString {
  present @0 :Bool;
  value @1 :Text;
}

struct IpV4 {
  octet1 @0 :UInt8;
  octet2 @1 :UInt8;
  octet3 @2 :UInt8;
  octet4 @3 :UInt8;
}

struct PrefixLen {
  value @0 :UInt8;
}

struct RawBytes {
  bytes @0 :Data;
}

struct Holder {
  optStr @0 :OptString;
  optIp @1 :IpV4;
  optStrList @2 :List(OptString);
  nestedIps @3 :List(List(IpV4));
  ipBytes @4 :IpV4;
  raw @5 :RawBytes;
  boxedIp @6 :IpV4;
  arcedOpt @7 :OptString;
  renamedWire @8 :OptString;
  skippedRead @9 :OptString;
  skippedWrite @10 :OptString;
  defaultRead @11 :IpV4;
}

struct UnionHolder {
  union {
    optStr @0 :OptString;
    boxedIp @1 :IpV4;
    arcedOpt @2 :OptString;
    prefix @3 :PrefixLen;
  }
}

struct StructUnionHolder {
  union {
    optStr @0 :OptString;
    ip @1 :IpV4;
  }
}

struct FallibleHolder {
  prefix @0 :PrefixLen;
  prefixes @1 :List(PrefixLen);
  which :union {
    ok @2 :Void;
    prefix @3 :PrefixLen;
  }
}

struct ViaHolder {
  ip @0 :IpV4;
  optIp @1 :IpV4;
  prefixes @2 :List(PrefixLen);
}

