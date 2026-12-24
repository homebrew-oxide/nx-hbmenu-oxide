// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbmenu Authors

//! The time, the battery, the network and the temperature. A service that is missing leaves its
//! part of the screen empty.

use alloc::string::String;
use core::net::Ipv4Addr;

use hbmenu_core::Status;
use hbmenu_core::assets::AssetId;
use nx::Horizon;
use nx::app::Services;
use nx::services::applet::AppletType;
use nx::services::nifm::{self, InternetConnectionStatus, InternetConnectionType};
use nx::services::psm::{ChargerType, PowerStateManager};
use nx::services::ts::{self, DeviceCode, Location, TemperatureSensor};

enum Temperature {
    Old(TemperatureSensor<Horizon>),
    Session(ts::Session<Horizon>),
}

pub struct Monitor {
    battery: Option<PowerStateManager<Horizon>>,
    network: Option<nifm::GeneralService<Horizon>>,
    temperature: Option<Temperature>,
    frames: u32,
    pub address: Ipv4Addr,
    status: Status,
}

/// Network and temperature are read once a second.
const INTERVAL: u32 = 60;

impl Monitor {
    pub fn new(services: &Services) -> Self {
        let sm = &services.sm;
        let temperature = TemperatureSensor::open(sm).ok().and_then(|sensor| {
            Some(if sm.version().at_least(17, 0, 0) {
                Temperature::Session(sensor.open_session(DeviceCode::LOCATION_INTERNAL).ok()?)
            } else {
                Temperature::Old(sensor)
            })
        });
        let applet_mode = services.applet.as_ref().is_some_and(|applet| {
            let kind = applet.applet_type();
            kind != AppletType::APPLICATION && kind != AppletType::SYSTEM_APPLICATION
        });
        let info = nx::env::loader_info();
        let info = info.split(|&b| b == 0).next().unwrap_or_default();
        Self {
            battery: PowerStateManager::open(sm).ok(),
            network: nifm::GeneralService::open(sm, nifm::ServiceType::USER).ok(),
            temperature,
            frames: 0,
            address: Ipv4Addr::LOCALHOST,
            status: Status {
                applet_mode,
                loader_info: (!info.is_empty()).then(|| String::from_utf8_lossy(info).into_owned()),
                ..Status::default()
            },
        }
    }

    fn network_icon(&self) -> AssetId {
        let connection = self
            .network
            .as_ref()
            .and_then(|service| service.internet_connection_status().ok());
        let Some(connection) = connection else {
            return AssetId::AirplaneIcon;
        };
        if connection.connection_type == InternetConnectionType::ETHERNET {
            return if connection.status == InternetConnectionStatus::CONNECTED {
                AssetId::EthIcon
            } else {
                AssetId::EthNoneIcon
            };
        }
        match connection.wifi_strength {
            0 => AssetId::WifiNoneIcon,
            3 => AssetId::Wifi3Icon,
            2 => AssetId::Wifi2Icon,
            _ => AssetId::Wifi1Icon,
        }
    }

    fn read_temperature(&self) -> Option<i32> {
        match self.temperature.as_ref()? {
            Temperature::Old(sensor) => sensor.temperature(Location::INTERNAL).ok(),
            Temperature::Session(session) => session.temperature().ok().map(|t| t as i32),
        }
    }

    /// The status for the next frame.
    pub fn update(&mut self) -> &Status {
        if self.frames == 0 {
            self.status.network = Some(self.network_icon());
            self.status.temperature = self.read_temperature();
            self.address = self
                .network
                .as_ref()
                .and_then(|service| service.current_ip_address().ok())
                .map_or(Ipv4Addr::LOCALHOST, |address| address.addr.into());
        }
        self.frames = (self.frames + 1) % INTERVAL;

        if let (Some(now), Some(zone)) = (nx::time::now(), nx::time::time_zone()) {
            let local = now.as_secs().saturating_add_signed(zone.offset.into());
            let date = nx::time::calendar_time(local);
            self.status.time = (date.hour, date.minute, date.second);
        }
        self.status.battery = self.battery.as_ref().and_then(|battery| {
            let charge = battery.battery_charge_percentage().ok()?;
            let charger = battery.charger_type().ok();
            Some((
                charge,
                charger.is_some_and(|it| it != ChargerType::UNCONNECTED),
            ))
        });
        &self.status
    }
}
