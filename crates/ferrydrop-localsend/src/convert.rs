//! Translates between the types of LocalSend and FerryDrop.

use ferrydrop_core::{Device, DeviceKind, text::clean_name};
use localsend::{
    discovery::{DeviceChannel, DiscoveredDevice, HttpChannel, StatefulDevice},
    http::{dto_v2::RegisterDtoV2, server::PeerIp},
    model::discovery::{DeviceType, ProtocolType},
};

/// The best encrypted way to reach a device. Plain HTTP is ignored on purpose.
pub(crate) fn secure_channel(device: &StatefulDevice) -> Option<&HttpChannel> {
    device
        .get_ranked_channels()
        .into_iter()
        .filter_map(DeviceChannel::http)
        .find(|channel| channel.protocol == ProtocolType::Https)
}

pub(crate) fn to_device(device: &StatefulDevice) -> Option<Device> {
    let channel = secure_channel(device)?;
    let info = &device.device;

    Some(Device {
        id: info.fingerprint.clone(),
        name: clean_name(&info.alias),
        kind: to_kind(info.device_type.as_ref()),
        model: info.device_model.as_deref().map(clean_name),
        address: channel.host.clone(),
    })
}

pub(crate) fn to_kind(kind: Option<&DeviceType>) -> DeviceKind {
    match kind {
        Some(DeviceType::Mobile) => DeviceKind::Phone,
        Some(DeviceType::Web) => DeviceKind::Browser,
        Some(DeviceType::Headless | DeviceType::Server) => DeviceKind::Server,
        Some(DeviceType::Desktop) | None => DeviceKind::Computer,
    }
}

pub(crate) fn from_kind(kind: DeviceKind) -> DeviceType {
    match kind {
        DeviceKind::Phone => DeviceType::Mobile,
        DeviceKind::Computer => DeviceType::Desktop,
        DeviceKind::Browser => DeviceType::Web,
        DeviceKind::Server => DeviceType::Headless,
    }
}

/// A device that contacted this one, as LocalSend describes it.
pub(crate) fn inbound_device(ip: PeerIp, info: RegisterDtoV2) -> DiscoveredDevice {
    DiscoveredDevice {
        alias: info.alias,
        version: info.version,
        device_model: info.device_model,
        device_type: info.device_type,
        fingerprint: info.fingerprint,
        channel: DeviceChannel::Http(HttpChannel {
            host: ip.to_string(),
            port: info.port,
            protocol: info.protocol,
        }),
        download: info.download,
    }
}
