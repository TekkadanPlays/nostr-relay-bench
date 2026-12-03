use sha2::{Digest, Sha256};
use std::collections::HashSet;

pub const NEG_VERSION_1: u8 = 0x61;
const FP_LEN: usize = 16;
const ID_LIST_THRESHOLD: usize = 8;
const SPLIT_BUCKETS: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct NegItem {
    pub ts: u64,
    pub id: [u8; 32],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NegMode {
    Skip,
    Fingerprint([u8; FP_LEN]),
    IdList(Vec<[u8; 32]>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NegRange {
    pub upper: NegItem,
    pub mode: NegMode,
}

fn encode_varint(mut v: u64, out: &mut Vec<u8>) {
    let mut stack = [0u8; 10];
    let mut len = 0usize;
    loop {
        stack[len] = (v & 0x7f) as u8;
        len += 1;
        v >>= 7;
        if v == 0 {
            break;
        }
    }
    for i in (0..len).rev() {
        let mut b = stack[i];
        if i > 0 {
            b |= 0x80;
        }
        out.push(b);
    }
}

fn decode_varint(buf: &[u8], cur: &mut usize) -> Result<u64, String> {
    let mut acc: u64 = 0;
    for step in 0..10 {
        let b = *buf.get(*cur).ok_or("negentropy EOF")?;
        *cur += 1;
        acc = (acc << 7) | u64::from(b & 0x7f);
        if (b & 0x80) == 0 {
            return Ok(acc);
        }
        if step == 9 {
            return Err("negentropy varint overflow".into());
        }
    }
    Err("negentropy varint overflow".into())
}

fn add_256_le(acc: &mut [u8; 32], item: &[u8; 32]) {
    let mut carry: u16 = 0;
    for i in 0..32 {
        let sum = u16::from(acc[i]) + u16::from(item[i]) + carry;
        acc[i] = (sum & 0xff) as u8;
        carry = sum >> 8;
    }
}

pub fn compute_fingerprint(items: &[NegItem]) -> [u8; FP_LEN] {
    let mut sum = [0u8; 32];
    for it in items {
        add_256_le(&mut sum, &it.id);
    }
    let mut buf = Vec::with_capacity(42);
    buf.extend_from_slice(&sum);
    encode_varint(items.len() as u64, &mut buf);
    let d = Sha256::digest(&buf);
    let mut out = [0u8; FP_LEN];
    out.copy_from_slice(&d[..FP_LEN]);
    out
}

pub fn encode_message(ranges: &[NegRange]) -> Vec<u8> {
    let mut out = Vec::with_capacity(1 + ranges.len() * 24);
    out.push(NEG_VERSION_1);
    let mut prev_ts = 0u64;
    for r in ranges {
        let (ts, id_prefix) = if r.upper.ts == u64::MAX {
            (u64::MAX, &[][..])
        } else {
            let plen = r.upper.id.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
            (r.upper.ts, &r.upper.id[..plen])
        };
        if ts == u64::MAX {
            encode_varint(0, &mut out);
        } else {
            encode_varint(ts.saturating_sub(prev_ts).saturating_add(1), &mut out);
            prev_ts = ts;
        }
        encode_varint(id_prefix.len() as u64, &mut out);
        out.extend_from_slice(id_prefix);
        match &r.mode {
            NegMode::Skip => encode_varint(0, &mut out),
            NegMode::Fingerprint(fp) => {
                encode_varint(1, &mut out);
                out.extend_from_slice(fp);
            }
            NegMode::IdList(ids) => {
                encode_varint(2, &mut out);
                encode_varint(ids.len() as u64, &mut out);
                for id in ids {
                    out.extend_from_slice(id);
                }
            }
        }
    }
    out
}

pub fn decode_message(bytes: &[u8]) -> Result<Vec<NegRange>, String> {
    if bytes.is_empty() {
        return Err("empty negentropy msg".into());
    }
    if bytes[0] != NEG_VERSION_1 {
        return Err(format!("bad negentropy version 0x{:02x}", bytes[0]));
    }
    let mut cur = 1usize;
    let mut prev_ts = 0u64;
    let mut ranges = Vec::new();
    while cur < bytes.len() {
        let ets = decode_varint(bytes, &mut cur)?;
        let ts = if ets == 0 {
            u64::MAX
        } else {
            let v = prev_ts.saturating_add(ets - 1);
            prev_ts = v;
            v
        };
        let plen = decode_varint(bytes, &mut cur)? as usize;
        if plen > 32 || cur + plen > bytes.len() {
            return Err("bad prefix".into());
        }
        let mut upper_id = [0u8; 32];
        upper_id[..plen].copy_from_slice(&bytes[cur..cur + plen]);
        cur += plen;
        let mode = match decode_varint(bytes, &mut cur)? {
            0 => NegMode::Skip,
            1 => {
                if cur + FP_LEN > bytes.len() {
                    return Err("truncated fp".into());
                }
                let mut fp = [0u8; FP_LEN];
                fp.copy_from_slice(&bytes[cur..cur + FP_LEN]);
                cur += FP_LEN;
                NegMode::Fingerprint(fp)
            }
            2 => {
                let n = decode_varint(bytes, &mut cur)? as usize;
                let nbytes = n.saturating_mul(32);
                if cur + nbytes > bytes.len() {
                    return Err("truncated ids".into());
                }
                let mut ids = Vec::with_capacity(n);
                for _ in 0..n {
                    let mut id = [0u8; 32];
                    id.copy_from_slice(&bytes[cur..cur + 32]);
                    cur += 32;
                    ids.push(id);
                }
                NegMode::IdList(ids)
            }
            other => return Err(format!("unknown neg mode {other}")),
        };
        ranges.push(NegRange {
            upper: NegItem { ts, id: upper_id },
            mode,
        });
    }
    Ok(ranges)
}

fn minimal_split_bound(prev: &NegItem, curr: &NegItem) -> NegItem {
    if curr.ts != prev.ts {
        return NegItem {
            ts: curr.ts,
            id: [0u8; 32],
        };
    }
    let diff = prev
        .id
        .iter()
        .zip(curr.id.iter())
        .position(|(a, b)| a != b)
        .unwrap_or(31);
    let mut id = [0u8; 32];
    id[..=diff].copy_from_slice(&curr.id[..=diff]);
    NegItem { ts: curr.ts, id }
}

pub struct NegClient {
    items: Vec<NegItem>,
    our_ids: HashSet<[u8; 32]>,
    pub need: HashSet<[u8; 32]>,
}

impl NegClient {
    pub fn new(mut items: Vec<NegItem>) -> Self {
        items.sort();
        items.dedup();
        let our_ids = items.iter().map(|i| i.id).collect();
        Self {
            items,
            our_ids,
            need: HashSet::new(),
        }
    }

    pub fn initial_hex(&self) -> String {
        let mode = if self.items.len() <= ID_LIST_THRESHOLD {
            NegMode::IdList(self.items.iter().map(|i| i.id).collect())
        } else {
            NegMode::Fingerprint(compute_fingerprint(&self.items))
        };
        hex::encode(encode_message(&[NegRange {
            upper: NegItem {
                ts: u64::MAX,
                id: [0u8; 32],
            },
            mode,
        }]))
    }

    fn slice_range(&self, lower_incl: &NegItem, upper_excl: &NegItem) -> &[NegItem] {
        let start = self.items.partition_point(|it| it < lower_incl);
        let end = if upper_excl.ts == u64::MAX {
            self.items.len()
        } else {
            self.items.partition_point(|it| it < upper_excl)
        };
        if start >= end {
            &[]
        } else {
            &self.items[start..end]
        }
    }

    /// Process a server `NEG-MSG` hex payload. Returns `Ok(None)` when reconciliation is done,
    /// or `Ok(Some(next_hex))` to send back to the relay.
    pub fn step_hex(&mut self, server_hex: &str) -> Result<Option<String>, String> {
        let raw = hex::decode(server_hex).map_err(|e| e.to_string())?;
        let incoming = decode_message(&raw)?;
        if incoming.is_empty() {
            return Ok(None);
        }

        let mut out_ranges = Vec::new();
        let mut has_work = false;
        let mut pending_skip: Option<NegItem> = None;
        let mut prev_bound = NegItem {
            ts: 0,
            id: [0u8; 32],
        };

        for r in incoming {
            let slice = self.slice_range(&prev_bound, &r.upper);
            match r.mode {
                NegMode::Skip => {
                    pending_skip = Some(r.upper.clone());
                }
                NegMode::Fingerprint(srv_fp) => {
                    if compute_fingerprint(slice) == srv_fp {
                        pending_skip = Some(r.upper.clone());
                    } else {
                        has_work = true;
                        if let Some(su) = pending_skip.take() {
                            out_ranges.push(NegRange {
                                upper: su,
                                mode: NegMode::Skip,
                            });
                        }
                        if slice.len() <= ID_LIST_THRESHOLD {
                            out_ranges.push(NegRange {
                                upper: r.upper.clone(),
                                mode: NegMode::IdList(slice.iter().map(|i| i.id).collect()),
                            });
                        } else {
                            let step = (slice.len() / SPLIT_BUCKETS).max(1);
                            let mut idx = 0usize;
                            while idx < slice.len() {
                                let next = (idx + step).min(slice.len());
                                let sub = &slice[idx..next];
                                let up = if next == slice.len() {
                                    r.upper.clone()
                                } else {
                                    minimal_split_bound(&slice[next - 1], &slice[next])
                                };
                                if sub.len() <= ID_LIST_THRESHOLD {
                                    out_ranges.push(NegRange {
                                        upper: up,
                                        mode: NegMode::IdList(sub.iter().map(|i| i.id).collect()),
                                    });
                                } else {
                                    out_ranges.push(NegRange {
                                        upper: up,
                                        mode: NegMode::Fingerprint(compute_fingerprint(sub)),
                                    });
                                }
                                idx = next;
                            }
                        }
                    }
                }
                NegMode::IdList(srv_ids) => {
                    for id in srv_ids {
                        if !self.our_ids.contains(&id) {
                            self.need.insert(id);
                        }
                    }
                    pending_skip = Some(r.upper.clone());
                }
            }
            prev_bound = r.upper;
        }

        if !has_work {
            return Ok(None);
        }
        Ok(Some(hex::encode(encode_message(&out_ranges))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server_reconcile(server: &[NegItem], msg_hex: &str) -> String {
        let raw = hex::decode(msg_hex).unwrap();
        let incoming = decode_message(&raw).unwrap();
        let mut out = Vec::new();
        let mut skip: Option<NegItem> = None;
        let mut prev = NegItem { ts: 0, id: [0u8; 32] };
        let slice_of = |lo: &NegItem, hi: &NegItem| -> &[NegItem] {
            let s = server.partition_point(|x| x < lo);
            let e = if hi.ts == u64::MAX { server.len() } else { server.partition_point(|x| x < hi) };
            if s >= e { &[] } else { &server[s..e] }
        };
        for r in incoming {
            let sl = slice_of(&prev, &r.upper);
            match r.mode {
                NegMode::Skip => skip = Some(r.upper.clone()),
                NegMode::Fingerprint(fp) if compute_fingerprint(sl) == fp => skip = Some(r.upper.clone()),
                NegMode::Fingerprint(_) => {
                    if let Some(su) = skip.take() {
                        out.push(NegRange { upper: su, mode: NegMode::Skip });
                    }
                    if sl.len() <= ID_LIST_THRESHOLD {
                        out.push(NegRange { upper: r.upper.clone(), mode: NegMode::IdList(sl.iter().map(|i| i.id).collect()) });
                    } else {
                        let step = (sl.len() / SPLIT_BUCKETS).max(1);
                        let mut idx = 0;
                        while idx < sl.len() {
                            let next = (idx + step).min(sl.len());
                            let sub = &sl[idx..next];
                            let up = if next == sl.len() { r.upper.clone() } else { minimal_split_bound(&sl[next - 1], &sl[next]) };
                            out.push(NegRange {
                                upper: up,
                                mode: if sub.len() <= ID_LIST_THRESHOLD {
                                    NegMode::IdList(sub.iter().map(|i| i.id).collect())
                                } else {
                                    NegMode::Fingerprint(compute_fingerprint(sub))
                                },
                            });
                            idx = next;
                        }
                    }
                }
                NegMode::IdList(_) => {
                    if let Some(su) = skip.take() {
                        out.push(NegRange { upper: su, mode: NegMode::Skip });
                    }
                    out.push(NegRange { upper: r.upper.clone(), mode: NegMode::IdList(sl.iter().map(|i| i.id).collect()) });
                }
            }
            prev = r.upper;
        }
        hex::encode(encode_message(&out))
    }

    #[test]
    fn reconciles_large_90pct_set() {
        let mut server = Vec::new();
        let mut client_items = Vec::new();
        let mut missing = HashSet::new();
        for i in 0..1200u64 {
            let mut id = [0u8; 32];
            id[..8].copy_from_slice(&i.to_le_bytes());
            let it = NegItem { ts: 1_700_000_000 + i, id };
            if i % 10 == 0 {
                missing.insert(id);
            } else {
                client_items.push(it.clone());
            }
            server.push(it);
        }
        server.sort();
        let mut client = NegClient::new(client_items);
        let mut msg = client.initial_hex();
        for _ in 0..8 {
            let resp = server_reconcile(&server, &msg);
            match client.step_hex(&resp).unwrap() {
                None => break,
                Some(next) => msg = next,
            }
        }
        assert_eq!(client.need, missing);
    }
}
