//! A single mDNS daemon feeds the browsers registered by plugins.
use super::{Runtime, Shared};
use anyhow::Result;
use mdns_sd::{ResolvedService, ServiceDaemon, ServiceEvent};
use std::{collections::BTreeMap, net::IpAddr, thread};

pub(crate) fn interface_ips() -> impl Iterator<Item = IpAddr> {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .map(|i| i.ip())
}

#[derive(Clone, Copy)]
pub struct Browser {
    pub service_type: &'static str,
    pub resolve: fn(&ResolvedService) -> Vec<String>,
    pub publish: fn(&mut Runtime, Result<Vec<String>>),
}

impl Browser {
    fn fail(self, state: &Shared, error: anyhow::Error) {
        let mut state = state.lock().unwrap();
        if !state.quit {
            state.log(format!(
                "Discovery for {} failed: {error}",
                self.service_type
            ));
            (self.publish)(&mut state, Err(error));
        }
    }
}

fn browse(state: Shared, service: &ServiceDaemon, browser: Browser) -> Result<()> {
    let events = service.browse(browser.service_type)?;
    thread::spawn(move || {
        let mut entries = BTreeMap::new();
        while let Ok(event) = events.recv() {
            match event {
                ServiceEvent::ServiceResolved(info) => {
                    let targets = (browser.resolve)(&info);
                    entries.insert(info.get_fullname().to_owned(), targets);
                }
                ServiceEvent::ServiceRemoved(_, name) => {
                    entries.remove(&name);
                }
                _ => continue,
            }
            let targets = entries.values().flatten().cloned().collect();
            let mut s = state.lock().unwrap();
            if s.quit {
                return;
            }
            (browser.publish)(&mut s, Ok(targets));
        }
        browser.fail(&state, anyhow::anyhow!("mDNS browser disconnected"));
    });
    Ok(())
}

pub(super) fn start(state: &Shared, browsers: Vec<Browser>) -> Option<ServiceDaemon> {
    let service = match ServiceDaemon::new() {
        Ok(service) => service,
        Err(error) => {
            for browser in browsers {
                browser.fail(state, anyhow::anyhow!("{error}"));
            }
            return None;
        }
    };
    for browser in browsers {
        if let Err(e) = browse(state.clone(), &service, browser) {
            browser.fail(state, e);
        }
    }
    Some(service)
}
