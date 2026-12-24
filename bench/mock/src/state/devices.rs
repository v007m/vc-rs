use std::collections::HashMap;

/// The device sign-ins `/oauth/device` started (RFC 8628), by device code.
#[derive(Default)]
pub struct Devices {
    started: u64,
    codes: HashMap<String, Device>,
}

struct Device {
    user_code: String,
    approval: Approval,
}

/// Where a device sign-in stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Approval {
    Pending,
    Approved,
    Denied,
}

impl Devices {
    /// Starts a sign-in: its device code and the code the person enters. Neither holds an
    /// English word, so a test can look for any part of them in what vc wrote.
    pub fn start(&mut self) -> (String, String) {
        self.started += 1;
        let (device_code, user_code) = (format!("Dq7v{}-dc9Xw", self.started), format!("MOCK-{:04}", self.started));
        self.codes.insert(device_code.clone(), Device { user_code: user_code.clone(), approval: Approval::Pending });
        (device_code, user_code)
    }

    /// Approves or denies the sign-in whose user code is `user_code`; whether there is one.
    pub fn decide(&mut self, user_code: &str, approval: Approval) -> bool {
        let found = self.codes.values_mut().find(|device| device.user_code == user_code);
        found.map(|device| device.approval = approval).is_some()
    }

    /// Where the sign-in with `device_code` stands; an approved one is used up.
    pub fn poll(&mut self, device_code: &str) -> Option<Approval> {
        let approval = self.codes.get(device_code)?.approval;
        if approval == Approval::Approved {
            self.codes.remove(device_code);
        }
        Some(approval)
    }
}
