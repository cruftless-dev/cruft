
use rusty_x509::*;
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::record::TlsError;

const NODE_V26_3_0_BUNDLED_ROOTS: &str = include_str!("../assets/node-v26.3.0-bundled-roots.pem");
const NODE_V26_3_0_BUNDLED_ROOT_COUNT: usize = 120;

const BLOCKED_SPKI_SHA256: [[u8; 32]; 8] = [
    [
        0x49, 0xdd, 0x35, 0x3d, 0xc2, 0xb9, 0x19, 0xa3, 0x77, 0x06, 0x45, 0x11, 0x7d, 0x0e, 0x60,
        0xc1, 0x61, 0x15, 0xe7, 0xd1, 0xbc, 0x25, 0x9e, 0xef, 0xe7, 0x34, 0xb0, 0x0e, 0xa4, 0x34,
        0xfe, 0x5f,
    ],
    [
        0x5c, 0x06, 0x60, 0xa2, 0xb1, 0x64, 0x91, 0x0d, 0x8f, 0xf5, 0x89, 0xc1, 0x8e, 0x14, 0x55,
        0x2e, 0x9e, 0x0e, 0xc2, 0x37, 0xdc, 0xef, 0xe2, 0xcb, 0x73, 0x6d, 0x41, 0xa4, 0x81, 0x1f,
        0x81, 0xa0,
    ],
    [
        0x63, 0xec, 0xef, 0xee, 0x43, 0x1d, 0x49, 0x52, 0x3b, 0xc1, 0x13, 0x6c, 0x4e, 0x72, 0xd0,
        0x20, 0x6a, 0x47, 0x70, 0x86, 0xca, 0xf6, 0x06, 0xcd, 0x5c, 0xf0, 0x25, 0x68, 0x6c, 0x10,
        0x9c, 0xf8,
    ],
    [
        0x92, 0xc0, 0x63, 0xd6, 0x7e, 0x8f, 0x14, 0xdb, 0x71, 0xd2, 0x88, 0xe1, 0x12, 0x66, 0xff,
        0xda, 0xf6, 0x9c, 0xbf, 0x11, 0x5f, 0x7b, 0xab, 0x14, 0xf3, 0xbc, 0x2f, 0x68, 0xd2, 0x5e,
        0x0e, 0x30,
    ],
    [
        0xeb, 0xed, 0x64, 0x75, 0xc2, 0xc2, 0xd8, 0x0f, 0xcb, 0x19, 0x9f, 0x3f, 0xe8, 0xdd, 0x6e,
        0x6b, 0x3c, 0xe6, 0x0b, 0x77, 0xeb, 0x15, 0xd4, 0xe4, 0x2c, 0x3d, 0xec, 0x0c, 0x6f, 0x5b,
        0x51, 0x05,
    ],
    [
        0xec, 0x4f, 0xfa, 0x1a, 0xd0, 0xac, 0x88, 0x08, 0x13, 0x14, 0xb7, 0xaa, 0xff, 0xef, 0x6a,
        0x91, 0xf9, 0x7c, 0xd5, 0x72, 0x91, 0xbb, 0x5b, 0xa6, 0x86, 0xc5, 0x41, 0x5f, 0x5e, 0xb4,
        0xf6, 0xb6,
    ],
    [
        0x43, 0xbf, 0xfa, 0x19, 0xd6, 0xef, 0x65, 0x14, 0x51, 0xf6, 0x84, 0x1e, 0x01, 0x99, 0x31,
        0xe9, 0x6f, 0x6f, 0x2e, 0xae, 0xff, 0x28, 0xab, 0x4b, 0x6f, 0x1c, 0xe4, 0x57, 0x6d, 0xe2,
        0x71, 0x7b,
    ],
    [
        0xe0, 0x25, 0x4c, 0x7f, 0xcd, 0xc2, 0x65, 0xe2, 0xf0, 0xf8, 0xa4, 0x28, 0xda, 0xbb, 0x75,
        0xab, 0x4a, 0xe0, 0x39, 0xb4, 0x87, 0x2d, 0x62, 0xf5, 0xee, 0x57, 0xf0, 0x87, 0x7d, 0x5a,
        0x8a, 0x41,
    ],
];

fn ensure_spki_allowed(cert: &Certificate) -> Result<(), TlsError> {
    let digest = rusty_web_crypto::digest_sha256(&cert.subject_public_key_info.raw_der);
    if BLOCKED_SPKI_SHA256.contains(&digest) {
        Err(TlsError::CertificateRevoked)
    } else {
        Ok(())
    }
}

#[derive(Debug)]
pub struct TrustStore {
    certs: Vec<Certificate>,

    by_subject: HashMap<Vec<u8>, Vec<usize>>,

    partial_chain: bool,
}

impl TrustStore {
    pub fn new() -> Self {
        TrustStore {
            certs: Vec::new(),
            by_subject: HashMap::new(),
            partial_chain: false,
        }
    }

    pub fn set_partial_chain(&mut self, partial_chain: bool) {
        self.partial_chain = partial_chain;
    }

    pub fn contains_exact(&self, cert: &Certificate) -> bool {
        self.by_subject
            .get(&cert.subject.raw_der)
            .is_some_and(|idxs| {
                idxs.iter()
                    .any(|i| self.certs[*i].tbs_certificate == cert.tbs_certificate)
            })
    }

    pub fn len(&self) -> usize {
        self.certs.len()
    }
    pub fn is_empty(&self) -> bool {
        self.certs.is_empty()
    }

    pub fn add(&mut self, cert: Certificate) {
        let key = cert.subject.raw_der.clone();
        let idx = self.certs.len();
        self.certs.push(cert);
        self.by_subject.entry(key).or_default().push(idx);
    }

    pub fn add_pem_bundle(&mut self, pem: &str) -> Result<usize, TlsError> {
        let ders = pem_all_to_der(pem);
        let mut n = 0;
        for der in ders {

            if let Ok(cert) = parse_certificate(&der) {
                self.add(cert);
                n += 1;
            }
        }
        Ok(n)
    }

    pub fn load_node_v26_3_0_bundled() -> Result<Self, TlsError> {
        let mut store = Self::new();
        let added = store.add_pem_bundle(NODE_V26_3_0_BUNDLED_ROOTS)?;
        if added != NODE_V26_3_0_BUNDLED_ROOT_COUNT {
            return Err(TlsError::StoreLoad(format!(
                "pinned Node v26.3.0 bundled root corpus parsed {added} of {NODE_V26_3_0_BUNDLED_ROOT_COUNT} certificates"
            )));
        }
        Ok(store)
    }

    pub fn load_system_default() -> Result<Self, TlsError> {
        let mut store = {
            #[cfg(windows)]
            {
                Self::load_windows_root_store()?
            }
            #[cfg(not(windows))]
            {
                let mut store = TrustStore::new();
                let candidates = [
                    "/etc/ssl/certs/ca-certificates.crt",
                    "/etc/pki/tls/certs/ca-bundle.crt",
                    "/etc/ssl/cert.pem",
                    "/etc/ssl/ca-bundle.pem",
                ];
                let mut loaded = false;
                for path in &candidates {
                    if let Ok(contents) = std::fs::read_to_string(path) {
                        store.add_pem_bundle(&contents)?;
                        if !store.is_empty() {
                            loaded = true;
                            break;
                        }
                    }
                }
                if !loaded {
                    Err(TlsError::StoreLoad("no platform CA bundle found".into()))
                } else {
                    Ok(store)
                }?
            }
        };

        if let Ok(path) = std::env::var("NODE_EXTRA_CA_CERTS") {
            if !path.trim().is_empty() {
                let contents = std::fs::read_to_string(&path)
                    .map_err(|e| TlsError::StoreLoad(format!("NODE_EXTRA_CA_CERTS {path}: {e}")))?;
                store.add_pem_bundle(&contents)?;
            }
        }

        Ok(store)
    }

    #[cfg(windows)]
    fn load_windows_root_store() -> Result<Self, TlsError> {
        let mut store = TrustStore::new();
        for der in enumerate_windows_root_der()? {
            if let Ok(cert) = parse_certificate(&der) {
                store.add(cert);
            }
        }
        if store.is_empty() {
            return Err(TlsError::StoreLoad("Windows ROOT store empty".into()));
        }
        Ok(store)
    }

    #[cfg(windows)]
    pub fn add_windows_root_store(&mut self) -> Result<usize, TlsError> {
        let mut added = 0;
        for der in enumerate_windows_root_der()? {
            if let Ok(cert) = parse_certificate(&der) {
                self.add(cert);
                added += 1;
            }
        }
        if added == 0 {
            return Err(TlsError::StoreLoad("Windows ROOT store empty".into()));
        }
        Ok(added)
    }

    #[cfg(windows)]
    pub fn load_windows_root_pems() -> Result<Vec<String>, TlsError> {
        let mut pems = Vec::new();
        for der in enumerate_windows_root_der()? {
            if parse_certificate(&der).is_ok() {
                pems.push(der_to_pem_certificate(&der));
            }
        }
        if pems.is_empty() {
            return Err(TlsError::StoreLoad("Windows ROOT store empty".into()));
        }
        Ok(pems)
    }

    pub fn find_issuers(&self, child: &Certificate) -> Vec<&Certificate> {
        if let Some(idxs) = self.by_subject.get(&child.issuer.raw_der) {
            idxs.iter().map(|i| &self.certs[*i]).collect()
        } else {
            Vec::new()
        }
    }

    pub fn is_trust_anchor(&self, cert: &Certificate) -> bool {
        if cert.issuer.raw_der != cert.subject.raw_der {
            return false;
        }

        if let Some(idxs) = self.by_subject.get(&cert.subject.raw_der) {
            for i in idxs {
                if self.certs[*i].tbs_certificate == cert.tbs_certificate {
                    return true;
                }
            }
        }
        false
    }
}

fn verified_chain_cache() -> &'static Mutex<HashSet<([u8; 32], [u8; 32])>> {
    static CACHE: OnceLock<Mutex<HashSet<([u8; 32], [u8; 32])>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashSet::new()))
}

fn chain_fingerprint(leaf: &Certificate, intermediates: &[Certificate]) -> [u8; 32] {
    let mut buf = Vec::new();
    buf.extend_from_slice(&leaf.tbs_certificate);
    buf.extend_from_slice(&leaf.signature_value);
    for c in intermediates {
        buf.extend_from_slice(&c.tbs_certificate);
        buf.extend_from_slice(&c.signature_value);
    }
    rusty_web_crypto::digest_sha256(&buf)
}

fn trust_store_fingerprint(store: &TrustStore) -> [u8; 32] {
    let mut parts: Vec<&[u8]> = store
        .certs
        .iter()
        .map(|c| c.tbs_certificate.as_slice())
        .collect();
    parts.sort_unstable();
    let mut buf = Vec::new();
    for part in parts {
        buf.extend_from_slice(&(part.len() as u64).to_be_bytes());
        buf.extend_from_slice(part);
    }

    buf.push(store.partial_chain as u8);
    rusty_web_crypto::digest_sha256(&buf)
}

pub fn chain_walk(
    leaf: &Certificate,
    intermediates: &[Certificate],
    store: &TrustStore,
    max_depth: usize,
) -> Result<(), TlsError> {

    ensure_spki_allowed(leaf)?;
    for cert in intermediates {
        ensure_spki_allowed(cert)?;
    }
    let fp = chain_fingerprint(leaf, intermediates);
    let store_fp = trust_store_fingerprint(store);
    let cache = verified_chain_cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if cache.contains(&(fp, store_fp)) {
        return Ok(());
    }
    drop(cache);
    let result = chain_walk_uncached(leaf, intermediates, store, max_depth);
    if result.is_ok() {
        let mut cache = verified_chain_cache()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        if cache.len() >= 512 {
            cache.clear();
        }
        cache.insert((fp, store_fp));
    }
    result
}

pub fn validate_server_certificate(
    leaf: &Certificate,
    intermediates: &[Certificate],
    store: &TrustStore,
    max_depth: usize,
    hostname: &str,
    now: SystemTime,
) -> Result<(), TlsError> {
    chain_walk(leaf, intermediates, store, max_depth)?;
    validate_certificate_time(leaf, now)?;
    validate_server_auth_eku(leaf)?;
    validate_certificate_name(leaf, hostname)
}

pub fn validate_server_auth_eku(cert: &Certificate) -> Result<(), TlsError> {
    let Some(eku) = cert.extended_key_usage()? else {
        return Ok(());
    };
    if eku.usages.iter().any(|oid| {
        oid == "1.3.6.1.5.5.7.3.1"
            || oid == "2.5.29.37.0"
    }) {
        Ok(())
    } else {
        Err(TlsError::CertificatePurposeMismatch)
    }
}

pub fn validate_certificate_time(cert: &Certificate, now: SystemTime) -> Result<(), TlsError> {
    let not_before =
        x509_time_to_system_time(cert.validity.not_before_tag, &cert.validity.not_before)?;
    let not_after =
        x509_time_to_system_time(cert.validity.not_after_tag, &cert.validity.not_after)?;
    if now < not_before || now > not_after {
        return Err(TlsError::ValidityExpired);
    }
    Ok(())
}

pub fn validate_certificate_name(cert: &Certificate, hostname: &str) -> Result<(), TlsError> {
    if is_noncanonical_ip_hostname(hostname) {
        return Err(TlsError::NonCanonicalIpHostname(hostname.into()));
    }
    let host = hostname.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return Err(TlsError::CertificateNameMismatchWithCertificate {
            host: hostname.into(),
            certificate: cert.clone(),
        });
    }
    let sans = cert.subject_alt_names()?;
    let ip = host.parse::<IpAddr>().ok();

    let has_dns_san = sans
        .iter()
        .any(|name| matches!(name, GeneralName::DnsName(_)));
    if ip.is_some() || has_dns_san {
        let matched = sans.iter().any(|name| match (name, ip) {
            (GeneralName::DnsName(pattern), None) => dns_name_matches(pattern, &host),
            (GeneralName::IpAddress(bytes), Some(addr)) => ip_san_matches(bytes, addr),
            _ => false,
        });
        if matched {
            return Ok(());
        }
        return Err(TlsError::CertificateNameMismatchWithCertificate {
            host: hostname.into(),
            certificate: cert.clone(),
        });
    }
    if ip.is_none() {
        if let Some(cn) = cert.common_name() {
            if dns_name_matches(&cn.to_ascii_lowercase(), &host) {
                return Ok(());
            }
        }
    }
    Err(TlsError::CertificateNameMismatchWithCertificate {
        host: hostname.into(),
        certificate: cert.clone(),
    })
}

pub fn is_noncanonical_ip_hostname(hostname: &str) -> bool {
    let host = hostname.trim_end_matches('.');
    if host.parse::<IpAddr>().is_ok() {
        return false;
    }
    let Ok(ascii) = rusty_js_url::host::domain_to_ascii(host) else {
        return false;
    };
    rusty_js_url::host::ends_in_number(&ascii) && rusty_js_url::host::parse_ipv4(&ascii).is_some()
}

fn dns_name_matches(pattern: &str, host: &str) -> bool {
    let pattern = pattern.trim_end_matches('.').to_ascii_lowercase();
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if pattern == host {
        return true;
    }
    let Some(suffix) = pattern.strip_prefix("*.") else {
        return false;
    };
    if suffix.is_empty() || !host.ends_with(suffix) {
        return false;
    }
    let prefix_len = host.len().saturating_sub(suffix.len());
    prefix_len > 1
        && host.as_bytes().get(prefix_len - 1) == Some(&b'.')
        && !host[..prefix_len - 1].contains('.')
}

fn ip_san_matches(bytes: &[u8], addr: IpAddr) -> bool {
    match (bytes, addr) {
        ([a, b, c, d], IpAddr::V4(ip)) => Ipv4Addr::new(*a, *b, *c, *d) == ip,
        (b, IpAddr::V6(ip)) if b.len() == 16 => {
            let mut octets = [0u8; 16];
            octets.copy_from_slice(b);
            Ipv6Addr::from(octets) == ip
        }
        _ => false,
    }
}

fn x509_time_to_system_time(tag: u8, value: &[u8]) -> Result<SystemTime, TlsError> {
    let s = std::str::from_utf8(value).map_err(|_| TlsError::ValidityExpired)?;
    let (year, rest) = if tag == rusty_asn1_der::TAG_UTC_TIME {
        if s.len() != 13 || !s.ends_with('Z') {
            return Err(TlsError::ValidityExpired);
        }
        let yy = parse_digits(&s[0..2])?;
        let year = if yy >= 50 { 1900 + yy } else { 2000 + yy };
        (year, &s[2..12])
    } else if tag == rusty_asn1_der::TAG_GENERALIZED_TIME {
        if s.len() != 15 || !s.ends_with('Z') {
            return Err(TlsError::ValidityExpired);
        }
        (parse_digits(&s[0..4])?, &s[4..14])
    } else {
        return Err(TlsError::ValidityExpired);
    };
    let month = parse_digits(&rest[0..2])?;
    let day = parse_digits(&rest[2..4])?;
    let hour = parse_digits(&rest[4..6])?;
    let minute = parse_digits(&rest[6..8])?;
    let second = parse_digits(&rest[8..10])?;
    let days = days_from_civil(year, month, day).ok_or(TlsError::ValidityExpired)?;
    let seconds = days
        .checked_mul(86_400)
        .and_then(|v| v.checked_add((hour as i64) * 3600 + (minute as i64) * 60 + second as i64))
        .ok_or(TlsError::ValidityExpired)?;
    if seconds < 0 {
        return Err(TlsError::ValidityExpired);
    }
    Ok(UNIX_EPOCH + Duration::from_secs(seconds as u64))
}

fn parse_digits(s: &str) -> Result<i64, TlsError> {
    if !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(TlsError::ValidityExpired);
    }
    s.parse::<i64>().map_err(|_| TlsError::ValidityExpired)
}

fn days_from_civil(year: i64, month: i64, day: i64) -> Option<i64> {
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

fn chain_walk_uncached(
    leaf: &Certificate,
    intermediates: &[Certificate],
    store: &TrustStore,
    max_depth: usize,
) -> Result<(), TlsError> {
    let mut current = leaf;
    let mut ca_depth_below = 0usize;

    let mut current_from_store = false;
    for _depth in 0..max_depth {
        ensure_spki_allowed(current)?;

        if store.partial_chain && store.contains_exact(current) {
            return Ok(());
        }

        if current.issuer.raw_der == current.subject.raw_der {
            if store.is_trust_anchor(current) {

                match verify_signature(current, &current.subject_public_key_info) {
                    Ok(()) => {}
                    Err(X509Error::UnsupportedSigAlg(_)) => {}
                    Err(e) => return Err(e.into()),
                }
                return Ok(());
            }

            return Err(if std::ptr::eq(current, leaf) {
                TlsError::SelfSignedNotInTrust
            } else {
                TlsError::SelfSignedInChain
            });
        }

        let mut issuer_opt = None;
        let mut issuer_from_store = false;
        for candidate in store.find_issuers(current) {

            if (store.is_trust_anchor(candidate)
                || issuer_candidate_valid(candidate, current, ca_depth_below)?)
                && verify_signature(current, &candidate.subject_public_key_info).is_ok()
            {
                issuer_opt = Some(candidate);
                issuer_from_store = true;
                break;
            }
        }
        if issuer_opt.is_none() {
            for candidate in intermediates {
                if candidate.subject.raw_der == current.issuer.raw_der
                    && issuer_candidate_valid(candidate, current, ca_depth_below)?
                    && verify_signature(current, &candidate.subject_public_key_info).is_ok()
                {
                    issuer_opt = Some(candidate);
                    break;
                }
            }
        }

        let issuer_absent = store.find_issuers(current).is_empty()
            && !intermediates
                .iter()
                .any(|candidate| candidate.subject.raw_der == current.issuer.raw_der);

        let issuer = issuer_opt.ok_or(if current_from_store && issuer_absent {
            TlsError::IssuerCertNotFound
        } else if !std::ptr::eq(current, leaf) && issuer_absent {
            TlsError::IssuerNotFoundLocally
        } else {
            TlsError::NoIssuerFound
        })?;
        if current.is_ca()? {
            ca_depth_below = ca_depth_below.saturating_add(1);
        }
        current = issuer;
        current_from_store = issuer_from_store;
    }
    Err(TlsError::NoIssuerFound)
}

fn issuer_candidate_valid(
    issuer: &Certificate,
    child: &Certificate,
    ca_depth_below_child: usize,
) -> Result<bool, TlsError> {
    if issuer.subject.raw_der != child.issuer.raw_der {
        return Ok(false);
    }
    let ca_depth_below_issuer = if child.is_ca()? {
        ca_depth_below_child.saturating_add(1)
    } else {
        ca_depth_below_child
    };
    Ok(certificate_can_issue(issuer, ca_depth_below_issuer)?
        && issuer_name_constraints_allow_child(issuer, child)?)
}

fn certificate_can_issue(cert: &Certificate, ca_depth_below: usize) -> Result<bool, TlsError> {
    let Some(basic_constraints) = cert.basic_constraints()? else {
        return Ok(false);
    };
    if !basic_constraints.ca {
        return Ok(false);
    }
    if let Some(path_len) = basic_constraints.path_len_constraint {
        if ca_depth_below > path_len as usize {
            return Ok(false);
        }
    }
    if let Some(key_usage) = cert.key_usage()? {
        if !key_usage.key_cert_sign {
            return Ok(false);
        }
    }
    Ok(true)
}

fn issuer_name_constraints_allow_child(
    issuer: &Certificate,
    child: &Certificate,
) -> Result<bool, TlsError> {
    let Some(constraints) = issuer.name_constraints()? else {
        return Ok(true);
    };
    let child_names = certificate_constraint_names(child)?;
    if child_names.is_empty() {
        return Ok(false);
    }
    for name in &child_names {
        if constraints
            .excluded_subtrees
            .iter()
            .any(|subtree| general_name_within_subtree(name, &subtree.base))
        {
            return Err(TlsError::NameConstraintViolation);
        }
    }
    let has_supported_permitted = constraints.permitted_subtrees.iter().any(|subtree| {
        matches!(
            subtree.base,
            GeneralName::DnsName(_) | GeneralName::IpAddress(_)
        )
    });
    if has_supported_permitted {
        for name in &child_names {
            if !constraints
                .permitted_subtrees
                .iter()
                .any(|subtree| general_name_within_subtree(name, &subtree.base))
            {
                return Err(TlsError::NameConstraintViolation);
            }
        }
    }
    Ok(true)
}

fn certificate_constraint_names(cert: &Certificate) -> Result<Vec<GeneralName>, TlsError> {
    let sans = cert.subject_alt_names()?;
    if !sans.is_empty() {
        return Ok(sans);
    }
    Ok(cert
        .common_name()
        .map(|cn| vec![GeneralName::DnsName(cn.to_ascii_lowercase())])
        .unwrap_or_default())
}

fn general_name_within_subtree(name: &GeneralName, subtree: &GeneralName) -> bool {
    match (name, subtree) {
        (GeneralName::DnsName(name), GeneralName::DnsName(base)) => {
            dns_name_within_constraint(name, base)
        }
        (GeneralName::IpAddress(name), GeneralName::IpAddress(base)) => name == base,
        _ => false,
    }
}

fn dns_name_within_constraint(name: &str, base: &str) -> bool {
    let name = name.trim_end_matches('.').to_ascii_lowercase();
    let base = base.trim_end_matches('.').to_ascii_lowercase();
    if base.is_empty() {
        return false;
    }
    if let Some(suffix) = base.strip_prefix('.') {
        name == suffix || name.ends_with(&format!(".{suffix}"))
    } else {
        name == base
    }
}

#[cfg(windows)]
fn enumerate_windows_root_der() -> Result<Vec<Vec<u8>>, TlsError> {
    use std::os::raw::c_void;

    #[repr(C)]
    struct CertContext {
        dw_cert_encoding_type: u32,
        pb_cert_encoded: *const u8,
        cb_cert_encoded: u32,
        p_cert_info: *mut c_void,
        h_cert_store: *mut c_void,
    }

    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CertOpenSystemStoreW(h_prov: usize, sz: *const u16) -> *mut c_void;
        fn CertEnumCertificatesInStore(
            store: *mut c_void,
            prev: *const CertContext,
        ) -> *const CertContext;
        fn CertCloseStore(store: *mut c_void, flags: u32) -> i32;
    }

    let name: Vec<u16> = "ROOT".encode_utf16().chain(std::iter::once(0)).collect();
    let mut ders = Vec::new();
    unsafe {
        let h = CertOpenSystemStoreW(0, name.as_ptr());
        if h.is_null() {
            return Err(TlsError::StoreLoad(
                "CertOpenSystemStore(ROOT) failed".into(),
            ));
        }

        let mut ctx = CertEnumCertificatesInStore(h, std::ptr::null());
        while !ctx.is_null() {
            let c = &*ctx;
            if !c.pb_cert_encoded.is_null() && c.cb_cert_encoded > 0 {
                let der = std::slice::from_raw_parts(c.pb_cert_encoded, c.cb_cert_encoded as usize);
                ders.push(der.to_vec());
            }
            ctx = CertEnumCertificatesInStore(h, ctx);
        }
        CertCloseStore(h, 0);
    }
    if ders.is_empty() {
        return Err(TlsError::StoreLoad("Windows ROOT store empty".into()));
    }
    Ok(ders)
}

#[cfg(windows)]
fn der_to_pem_certificate(der: &[u8]) -> String {
    let encoded = base64_encode(der);
    let mut pem = String::from("-----BEGIN CERTIFICATE-----\n");
    for chunk in encoded.as_bytes().chunks(64) {
        pem.push_str(std::str::from_utf8(chunk).unwrap_or(""));
        pem.push('\n');
    }
    pem.push_str("-----END CERTIFICATE-----\n");
    pem
}

#[cfg(windows)]
fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = *chunk.get(1).unwrap_or(&0);
        let b2 = *chunk.get(2).unwrap_or(&0);
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(b2 & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verified_chain_cache_recovers_from_poisoning() {
        let _ = std::thread::spawn(|| {
            let _guard = verified_chain_cache().lock().unwrap();
            panic!("poison verified chain cache");
        })
        .join();

        let mut cache = verified_chain_cache()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        cache.clear();
        assert!(cache.is_empty());
    }

    #[test]
    fn node_v26_emudhra_spki_blocklist_contains_all_emergency_entries() {
        assert_eq!(BLOCKED_SPKI_SHA256.len(), 8);
        assert!(BLOCKED_SPKI_SHA256
            .iter()
            .all(|digest| digest.iter().any(|byte| *byte != 0)));
    }

    #[test]
    fn pinned_node_v26_bundled_corpus_is_complete_and_parseable() {
        let store = TrustStore::load_node_v26_3_0_bundled()
            .expect("pinned Node v26.3.0 root corpus must remain parseable");
        assert_eq!(store.len(), NODE_V26_3_0_BUNDLED_ROOT_COUNT);
    }

    #[test]
    fn noncanonical_ip_hostnames_are_detected_before_dns_matching() {
        for hostname in [
            "0127.0.0.1",
            "0177.0.0.1",
            "0x7f.0.0.1",
            "2130706433",
            "127.1",
            "\u{ff11}\u{ff12}\u{ff17}.0.0.1",
            "127\u{3002}0.0.1",
        ] {
            assert!(is_noncanonical_ip_hostname(hostname), "{hostname}");
        }
        assert!(!is_noncanonical_ip_hostname("127.0.0.1"));
        assert!(!is_noncanonical_ip_hostname("::1"));
        assert!(!is_noncanonical_ip_hostname("1.2.3.example"));
    }
}
