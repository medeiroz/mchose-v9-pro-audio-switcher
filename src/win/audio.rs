//! Core Audio: listing devices, reading and setting the defaults.

use anyhow::{Context, Result};
use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{ERROR_NOT_FOUND, PROPERTYKEY};
use windows::Win32::Media::Audio::{
    eCapture, eCommunications, eConsole, eMultimedia, eRender, EDataFlow, ERole, IMMDevice,
    IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator,
    DEVICE_STATE, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
    STGM_READ,
};

use crate::i18n;
use crate::model::{Device, Flow, Role};
use crate::switching::AudioSystem;

/// Undocumented Windows interface that audio switchers use to set the default
/// device. The ten methods before `SetDefaultEndpoint` only hold their place.
mod policy {
    #![allow(non_snake_case)] // the COM method keeps its Windows name

    use windows::core::{IUnknown, IUnknown_Vtbl, GUID, HRESULT, PCWSTR};
    use windows::Win32::Media::Audio::ERole;

    #[windows::core::interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    pub unsafe trait IPolicyConfig: IUnknown {
        unsafe fn m1(&self) -> HRESULT;
        unsafe fn m2(&self) -> HRESULT;
        unsafe fn m3(&self) -> HRESULT;
        unsafe fn m4(&self) -> HRESULT;
        unsafe fn m5(&self) -> HRESULT;
        unsafe fn m6(&self) -> HRESULT;
        unsafe fn m7(&self) -> HRESULT;
        unsafe fn m8(&self) -> HRESULT;
        unsafe fn m9(&self) -> HRESULT;
        unsafe fn m10(&self) -> HRESULT;
        pub unsafe fn SetDefaultEndpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
    }

    pub const CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
}

fn data_flow(flow: Flow) -> EDataFlow {
    match flow {
        Flow::Speaker => eRender,
        Flow::Microphone => eCapture,
    }
}

fn endpoint_role(role: Role) -> ERole {
    match role {
        Role::Console => eConsole,
        Role::Multimedia => eMultimedia,
        Role::Communications => eCommunications,
    }
}

fn enumerator() -> Result<IMMDeviceEnumerator> {
    // SAFETY: COM initialization is harmless to repeat on a thread; a thread
    // already in another apartment keeps it, which Core Audio accepts.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            .context(i18n::current().opening_audio)
    }
}

fn describe(device: &IMMDevice) -> Result<Device> {
    // SAFETY: the id string is allocated by COM and freed here.
    unsafe {
        let raw: PWSTR = device.GetId()?;
        let id = raw.to_string();
        CoTaskMemFree(Some(raw.0 as *const _));
        let name = device
            .OpenPropertyStore(STGM_READ)?
            .GetValue(&PKEY_Device_FriendlyName)?;
        Ok(Device {
            id: id?,
            name: name.to_string(),
        })
    }
}

pub struct CoreAudio {
    enumerator: IMMDeviceEnumerator,
}

impl CoreAudio {
    pub fn new() -> Result<CoreAudio> {
        Ok(CoreAudio {
            enumerator: enumerator()?,
        })
    }
}

impl AudioSystem for CoreAudio {
    fn active(&self, flow: Flow) -> Result<Vec<Device>> {
        // SAFETY: plain COM calls on interfaces we own.
        unsafe {
            let list = self
                .enumerator
                .EnumAudioEndpoints(data_flow(flow), DEVICE_STATE_ACTIVE)?;
            // A device that vanishes while being read is left out.
            Ok((0..list.GetCount()?)
                .filter_map(|i| list.Item(i).ok())
                .filter_map(|d| describe(&d).ok())
                .collect())
        }
    }

    fn default_device(&self, flow: Flow, role: Role) -> Result<Option<Device>> {
        // SAFETY: plain COM call.
        let found = unsafe {
            self.enumerator
                .GetDefaultAudioEndpoint(data_flow(flow), endpoint_role(role))
        };
        match found {
            Ok(device) => describe(&device).map(Some),
            Err(e) if e.code() == ERROR_NOT_FOUND.to_hresult() => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn set_default(&mut self, _flow: Flow, role: Role, id: &str) -> Result<()> {
        // The device id already says whether it plays or records.
        let id = HSTRING::from(id);
        // SAFETY: the id outlives the call.
        unsafe {
            let policy: policy::IPolicyConfig =
                CoCreateInstance(&policy::CLIENT, None, CLSCTX_ALL)?;
            policy
                .SetDefaultEndpoint(PCWSTR(id.as_ptr()), endpoint_role(role))
                .ok()?;
        }
        Ok(())
    }
}

#[windows::core::implement(IMMNotificationClient)]
struct Notifications(Box<dyn Fn() + Send + Sync>);

impl IMMNotificationClient_Impl for Notifications_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> windows::core::Result<()> {
        (self.0)();
        Ok(())
    }

    fn OnDeviceAdded(&self, _: &PCWSTR) -> windows::core::Result<()> {
        (self.0)();
        Ok(())
    }

    fn OnDeviceRemoved(&self, _: &PCWSTR) -> windows::core::Result<()> {
        (self.0)();
        Ok(())
    }

    fn OnDefaultDeviceChanged(
        &self,
        _: EDataFlow,
        _: ERole,
        _: &PCWSTR,
    ) -> windows::core::Result<()> {
        Ok(()) // the lists do not show which device is the default
    }

    fn OnPropertyValueChanged(&self, _: &PCWSTR, key: &PROPERTYKEY) -> windows::core::Result<()> {
        // Properties change often (volume and the like); only renames matter.
        if *key == PKEY_Device_FriendlyName {
            (self.0)();
        }
        Ok(())
    }
}

/// Calls back (from a system thread) while alive, whenever devices change.
pub struct Watcher {
    enumerator: IMMDeviceEnumerator,
    client: IMMNotificationClient,
}

pub fn watch(on_change: impl Fn() + Send + Sync + 'static) -> Result<Watcher> {
    let enumerator = enumerator()?;
    let client: IMMNotificationClient = Notifications(Box::new(on_change)).into();
    // SAFETY: unregistered in `Drop`, before the client is released.
    unsafe { enumerator.RegisterEndpointNotificationCallback(&client)? };
    Ok(Watcher { enumerator, client })
}

impl Drop for Watcher {
    fn drop(&mut self) {
        // SAFETY: registered in `watch`.
        let _ = unsafe {
            self.enumerator
                .UnregisterEndpointNotificationCallback(&self.client)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::is_headset;

    /// Reads the real machine: needs the headset's receiver plugged in.
    #[test]
    #[ignore = "needs the hardware"]
    fn lists_headset_and_defaults() {
        let audio = CoreAudio::new().unwrap();
        for flow in Flow::ALL {
            let active = audio.active(flow).unwrap();
            println!("{flow:?}: {active:#?}");
            assert!(active.iter().any(is_headset), "{flow:?}");
            let default = audio.default_device(flow, Role::Console).unwrap();
            println!("{flow:?} default: {default:?}");
            assert!(default.is_some_and(|d| !d.id.is_empty() && !d.name.is_empty()));
        }
    }
}
