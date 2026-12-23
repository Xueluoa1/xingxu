//! Collect 64-bit network counters on demand, once per system reading.
use std::{
    collections::HashMap,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::HANDLE,
    NetworkManagement::IpHelper::{
        CancelMibChangeNotify2, FreeMibTable, GetIfEntry2, GetIfTable2, GetIfTable2Ex,
        MibIfTableNormalWithoutStatistics, NotifyIpInterfaceChange, MIB_IF_ROW2,
        MIB_IPINTERFACE_ROW, MIB_NOTIFICATION_TYPE,
    },
    Networking::WinSock::AF_UNSPEC,
};

// Windows can reuse the index after hotplug. Never subtract between devices.
type Adapter = (u32, u64);
type Traffic = HashMap<Adapter, (u64, u64)>;
static NETWORK_CHANGE: AtomicU64 = AtomicU64::new(0);

unsafe extern "system" fn interface_changed(
    _: *const core::ffi::c_void,
    _: *const MIB_IPINTERFACE_ROW,
    _: MIB_NOTIFICATION_TYPE,
) {
    // No pointer into the host is shared with Windows, even during teardown.
    NETWORK_CHANGE.fetch_add(1, Ordering::Relaxed);
}

pub struct Network {
    watch: HANDLE,
    snapshot: Option<(Instant, u64)>,
    previous: Option<(Instant, Traffic)>,
}

impl Default for Network {
    fn default() -> Self {
        let mut watch = std::ptr::null_mut();
        let status = unsafe {
            NotifyIpInterfaceChange(AF_UNSPEC, Some(interface_changed), std::ptr::null(), 0, &mut watch)
        };
        if status != 0 { watch = std::ptr::null_mut(); }
        Self { watch, snapshot: None, previous: None }
    }
}

impl Drop for Network {
    fn drop(&mut self) {
        if !self.watch.is_null() {
            unsafe { CancelMibChangeNotify2(self.watch); }
        }
    }
}

fn read_adapter((index, luid): Adapter) -> Option<(u64, u64)> {
    unsafe {
        let mut row: MIB_IF_ROW2 = std::mem::zeroed();
        row.InterfaceLuid.Value = luid;
        if GetIfEntry2(&mut row) != 0 || row.InterfaceIndex != index
            || row.OperStatus != 1 || row.Type == 24 {
            return None;
        }
        Some((row.InOctets, row.OutOctets))
    }
}

fn active_counters(
    entries: &[MIB_IF_ROW2],
    mut counters: impl FnMut(&MIB_IF_ROW2) -> Option<(u64, u64)>,
) -> Option<Traffic> {
    let mut rows = HashMap::new();
    for entry in entries {
        if entry.OperStatus == 1 && entry.Type != 24 {
            let key = (entry.InterfaceIndex, unsafe { entry.InterfaceLuid.Value });
            rows.insert(key, counters(entry)?);
        }
    }
    Some(rows)
}

fn enumerate(selective: bool) -> Option<Traffic> {
    unsafe {
        let mut table = std::ptr::null_mut();
        let status = if selective {
            GetIfTable2Ex(MibIfTableNormalWithoutStatistics, &mut table)
        } else {
            GetIfTable2(&mut table)
        };
        if status != 0 || table.is_null() { return None; }
        let count = (*table).NumEntries as usize;
        let entries = std::slice::from_raw_parts((*table).Table.as_ptr(), count);
        let rows = active_counters(entries, |entry| {
            if selective {
                read_adapter((entry.InterfaceIndex, entry.InterfaceLuid.Value))
            } else {
                Some((entry.InOctets, entry.OutOctets))
            }
        });
        FreeMibTable(table.cast());
        rows
    }
}

fn refresh(rows: &Traffic, read: impl Fn(Adapter) -> Option<(u64, u64)>) -> Option<Traffic> {
    rows.keys().map(|&id| Some((id, read(id)?))).collect()
}

impl Network {
    fn counters(&mut self) -> Traffic {
        let generation = NETWORK_CHANGE.load(Ordering::Relaxed);
        // Also rediscover non-IP interfaces and missed events every five
        // readings. Without notifications, always re-enumerate.
        let valid = self.snapshot.is_some_and(|(at, g)| {
            g == generation && at.elapsed() < Duration::from_millis(4500)
        });
        if !self.watch.is_null() && valid {
            let fresh = self.previous.as_ref().and_then(|(_, rows)| refresh(rows, read_adapter));
            if let Some(rows) = fresh {
                if NETWORK_CHANGE.load(Ordering::Relaxed) == generation {
                    return rows;
                }
            }
        }
        self.snapshot = None;
        if let Some(rows) = enumerate(true) {
            self.snapshot = Some((Instant::now(), generation));
            return rows;
        }
        enumerate(false).unwrap_or_default()
    }

    pub fn rates(&mut self) -> (f64, f64) {
        let rows = self.counters();
        let now = Instant::now();
        let result = self.previous.as_ref().map_or((0., 0.), |(at, old)| {
            rates(old, &rows, now.duration_since(*at))
        });
        self.previous = Some((now, rows));
        result
    }
}

fn rates(old: &Traffic, rows: &Traffic, elapsed: Duration) -> (f64, f64) {
    let dt = elapsed.as_secs_f64().max(0.001);
    let mut rates = (0., 0.);
    for (id, (rx, tx)) in rows {
        if let Some((x, y)) = old.get(id) {
            rates.0 += rx.saturating_sub(*x) as f64 / dt;
            rates.1 += tx.saturating_sub(*y) as f64 / dt;
        }
    }
    rates
}

#[test]
#[ignore = "requires stable Windows adapters and IP interface notifications"]
fn live_network_snapshots() {
    let mut net = Network::default();
    assert!(!net.watch.is_null());
    let mut checked = 0;
    let mut cached = 0;
    for n in 0..12 {
        let before = enumerate(false).unwrap();
        let previous = net.snapshot;
        if n == 3 {
            // Exercise invalidation without changing the machine's network.
            NETWORK_CHANGE.fetch_add(1, Ordering::Relaxed);
        }
        net.rates();
        let after = enumerate(false).unwrap();
        let rows = &net.previous.as_ref().unwrap().1;
        if n == 3 { assert_ne!(previous, net.snapshot); }
        if previous.is_some() && previous == net.snapshot { cached += 1; }
        assert_eq!(rows.len(), before.len());
        for (id, &(rx, tx)) in rows {
            assert!((before[id].0..=after[id].0).contains(&rx));
            assert!((before[id].1..=after[id].1).contains(&tx));
            checked += 1;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    println!("cached snapshots={cached} counters checked={checked}");
    assert!(cached > 0 && checked > 0);
}

#[test]
fn refresh_checks_every_counter_and_rejects_partial_snapshots() {
    let old = Traffic::from([((1, 42), (9, 10)), ((2, 43), (3, 4))]);
    let fresh = refresh(&old, |_| Some((11, 12))).unwrap();
    assert_eq!(rates(&old, &fresh, Duration::from_secs(2)), (5., 5.));
    assert!(refresh(&old, |(index, _)| (index == 1).then_some((8, 9))).is_none());
}

#[test]
fn new_interfaces_and_counter_resets_never_spike_rates() {
    let old = Traffic::from([((1, 42), (9, 10)), ((2, 43), (3, 4))]);
    let new = Traffic::from([((1, 44), (10000, 20000)), ((2, 43), (1, 5))]);
    assert_eq!(rates(&old, &new, Duration::from_secs(1)), (0., 1.));
}

#[test]
fn network_samples_only_active_non_loopback_interfaces() {
    let row = |index, status, kind| {
        let mut r: MIB_IF_ROW2 = unsafe { std::mem::zeroed() };
        r.InterfaceIndex = index;
        r.OperStatus = status;
        r.Type = kind;
        r
    };
    let input = [row(1, 1, 24), row(2, 2, 6), row(3, 1, 6), row(4, 1, 71)];
    let mut queried = vec![];
    let rows = active_counters(&input, |r| {
        queried.push(r.InterfaceIndex);
        Some((u64::MAX, 42))
    }).unwrap();
    assert_eq!(queried, [3, 4]);
    assert_eq!(rows[&(4, 0)], (u64::MAX, 42));
    assert!(active_counters(&input, |r| (r.InterfaceIndex == 3).then_some((0, 0))).is_none());
    assert_eq!(active_counters(&input[..2], |_| unreachable!()), Some(HashMap::new()));
}
