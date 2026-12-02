//! OPNsense's WireGuard models (`OPNsense\Wireguard\*`): their classes have no code of
//! their own; the peers' and instances' field types are in `fields/wireguard`.

/// `OPNsense\Wireguard\Client`: the peers.
pub const CLIENT: &str = r"OPNsense\Wireguard\Client";

/// `OPNsense\Wireguard\Server`: the instances.
pub const SERVER: &str = r"OPNsense\Wireguard\Server";

/// `OPNsense\Wireguard\General`: WireGuard's switch.
pub const GENERAL: &str = r"OPNsense\Wireguard\General";
