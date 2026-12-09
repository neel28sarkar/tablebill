//! Encrypted (HTTPS) connections for waiter phones — with no internet needed.
//!
//! On first use TableBill makes its own small certificate authority (CA) for
//! this restaurant and keeps it inside the encrypted database. Each phone
//! trusts that CA once. TableBill then gives itself a fresh server
//! certificate for its current Wi-Fi address(es), signed by the CA.
//!
//! The CA is *name-constrained*: it can only ever vouch for private network
//! addresses (10.x, 172.16–31.x, 192.168.x) and for no internet name at all.
//! So even a stolen copy could never be used to imitate a bank or any website
//! on a waiter's phone.

use std::net::IpAddr;
use std::sync::Arc;

use base64::Engine;
use rcgen::{
    BasicConstraints, CertificateParams, CidrSubnet, DistinguishedName, DnType,
    ExtendedKeyUsagePurpose, GeneralSubtree, IsCa, KeyPair, KeyUsagePurpose, NameConstraints,
    SanType,
};
use sha2::{Digest, Sha256};
use tablebill_core::Store;

/// What screens and the phone set-up page show about the certificate.
#[derive(Clone, serde::Serialize)]
pub struct CaInfo {
    /// Name the phone shows in its settings once installed.
    pub name: String,
    /// SHA-256 fingerprint, "AB:CD:…".
    pub fingerprint: String,
    /// First 4 bytes of the fingerprint, easy to compare by eye ("AB12 CD34").
    pub short: String,
}

pub struct Authority {
    pub cert_pem: String,
    pub key_pem: String,
    pub der: Vec<u8>,
    pub info: CaInfo,
}

fn day(dt: chrono::DateTime<chrono::Utc>) -> time::OffsetDateTime {
    use chrono::Datelike;
    rcgen::date_time_ymd(dt.year(), dt.month() as u8, dt.day() as u8)
}

fn info_for(der: &[u8], name: String) -> CaInfo {
    let hash = Sha256::digest(der);
    let fingerprint = hash
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(":");
    let h = hex::encode_upper(&hash[..4]);
    CaInfo {
        name,
        fingerprint,
        short: format!("{} {}", &h[..4], &h[4..]),
    }
}

fn ca_params(business: &str) -> Result<(CertificateParams, String), rcgen::Error> {
    let mut p = CertificateParams::default();
    let tag = hex::encode_upper(rand::random::<[u8; 2]>());
    let biz: String = business
        .chars()
        .filter(|c| !c.is_control())
        .take(40)
        .collect();
    let name = if biz.trim().is_empty() {
        format!("TableBill Wi-Fi {tag}")
    } else {
        format!("TableBill Wi-Fi {tag} - {}", biz.trim())
    };
    let mut dn = DistinguishedName::new();
    dn.push(DnType::CommonName, name.clone());
    dn.push(DnType::OrganizationName, "TableBill (this restaurant only)");
    p.distinguished_name = dn;
    p.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
    p.key_usages = vec![
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::CrlSign,
        KeyUsagePurpose::DigitalSignature,
    ];
    let now = chrono::Utc::now();
    p.not_before = day(now - chrono::Duration::days(2));
    p.not_after = day(now + chrono::Duration::days(365 * 10));
    p.name_constraints = Some(NameConstraints {
        permitted_subtrees: vec![
            GeneralSubtree::IpAddress(CidrSubnet::from_v4_prefix([10, 0, 0, 0], 8)),
            GeneralSubtree::IpAddress(CidrSubnet::from_v4_prefix([172, 16, 0, 0], 12)),
            GeneralSubtree::IpAddress(CidrSubnet::from_v4_prefix([192, 168, 0, 0], 16)),
            // No real internet name ends in .invalid, so no website name is allowed.
            GeneralSubtree::DnsName("tablebill.invalid".into()),
        ],
        excluded_subtrees: vec![],
    });
    let mut serial = rand::random::<[u8; 16]>();
    serial[0] &= 0x7f;
    p.serial_number = Some(serial.to_vec().into());
    Ok((p, name))
}

fn generate(business: &str) -> Result<(String, String), rcgen::Error> {
    let key = KeyPair::generate()?;
    let (params, _) = ca_params(business)?;
    let cert = params.self_signed(&key)?;
    Ok((cert.pem(), key.serialize_pem()))
}

fn load(cert_pem: String, key_pem: String) -> Option<Authority> {
    let der = rustls_pemfile::certs(&mut cert_pem.as_bytes())
        .next()?
        .ok()?
        .to_vec();
    let params = CertificateParams::from_ca_cert_pem(&cert_pem).ok()?;
    let name = params
        .distinguished_name
        .get(&DnType::CommonName)
        .map(dn_text)
        .unwrap_or_else(|| "TableBill Wi-Fi".into());
    let info = info_for(&der, name);
    Some(Authority {
        cert_pem,
        key_pem,
        der,
        info,
    })
}

fn dn_text(v: &rcgen::DnValue) -> String {
    match v {
        rcgen::DnValue::Utf8String(s) => s.clone(),
        rcgen::DnValue::PrintableString(s) => s.as_str().to_string(),
        rcgen::DnValue::Ia5String(s) => s.as_str().to_string(),
        other => format!("{other:?}"),
    }
}

/// The certificate authority if one was already made (never creates one).
pub fn existing(store: &Store) -> Option<Authority> {
    store
        .tls_authority()
        .ok()
        .flatten()
        .and_then(|(c, k)| load(c, k))
}

/// This restaurant's certificate authority, made on first use.
pub fn authority(store: &Store) -> Result<Authority, String> {
    if let Some((c, k)) = store.tls_authority().map_err(|e| e.to_string())? {
        if let Some(a) = load(c, k) {
            return Ok(a);
        }
        tracing::warn!("stored Wi-Fi certificate unreadable; making a new one");
    }
    let (c, k) = generate(&store.settings().business.name).map_err(|e| e.to_string())?;
    store
        .set_tls_authority(None, &c, &k)
        .map_err(|e| e.to_string())?;
    load(c, k).ok_or_else(|| "could not read the new certificate".into())
}

/// Make a new authority (old phones must install the new one).
pub fn replace(store: &Store, actor: &tablebill_core::store::Actor) -> Result<Authority, String> {
    let (c, k) = generate(&store.settings().business.name).map_err(|e| e.to_string())?;
    store
        .set_tls_authority(Some(actor), &c, &k)
        .map_err(|e| e.to_string())?;
    load(c, k).ok_or_else(|| "could not read the new certificate".into())
}

/// TLS settings with a fresh server certificate for these addresses.
pub fn server_config(ca: &Authority, ips: &[IpAddr]) -> Result<Arc<rustls::ServerConfig>, String> {
    let ca_key = KeyPair::from_pem(&ca.key_pem).map_err(|e| e.to_string())?;
    let ca_params = CertificateParams::from_ca_cert_pem(&ca.cert_pem).map_err(|e| e.to_string())?;
    let issuer = ca_params.self_signed(&ca_key).map_err(|e| e.to_string())?;

    let key = KeyPair::generate().map_err(|e| e.to_string())?;
    let mut p = CertificateParams::default();
    let mut dn = DistinguishedName::new();
    dn.push(DnType::CommonName, "TableBill on this Wi-Fi");
    p.distinguished_name = dn;
    p.subject_alt_names = ips.iter().map(|ip| SanType::IpAddress(*ip)).collect();
    p.is_ca = IsCa::ExplicitNoCa;
    p.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    p.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    p.use_authority_key_identifier_extension = true;
    let now = chrono::Utc::now();
    p.not_before = day(now - chrono::Duration::days(2));
    // Apple devices refuse server certificates valid for more than 825 days;
    // a new one is made every time TableBill starts or the address changes.
    p.not_after = day(now + chrono::Duration::days(390));
    let mut serial = rand::random::<[u8; 16]>();
    serial[0] &= 0x7f;
    p.serial_number = Some(serial.to_vec().into());
    let leaf = p
        .signed_by(&key, &issuer, &ca_key)
        .map_err(|e| e.to_string())?;

    // The pure-Rust "ring" crypto builds on every computer, old and new.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let chain = vec![
        leaf.der().clone(),
        rustls::pki_types::CertificateDer::from(ca.der.clone()),
    ];
    let pk = rustls::pki_types::PrivateKeyDer::try_from(key.serialize_der())
        .map_err(|e| e.to_string())?;
    let mut cfg = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_no_client_auth()
        .with_single_cert(chain, pk)
        .map_err(|e| e.to_string())?;
    cfg.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Ok(Arc::new(cfg))
}

/// iPhone / iPad "profile" that installs the certificate.
pub fn mobileconfig(ca: &Authority) -> String {
    let b64 = base64::engine::general_purpose::STANDARD.encode(&ca.der);
    let id = &ca.info.fingerprint.replace(':', "")[..16];
    let uuid = |seed: &str| {
        let h = hex::encode(Sha256::digest(
            format!("{seed}{}", ca.info.fingerprint).as_bytes(),
        ));
        format!(
            "{}-{}-{}-{}-{}",
            &h[0..8],
            &h[8..12],
            &h[12..16],
            &h[16..20],
            &h[20..32]
        )
        .to_uppercase()
    };
    let name = xml_escape(&ca.info.name);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>PayloadContent</key>
  <array>
    <dict>
      <key>PayloadCertificateFileName</key><string>TableBill-certificate.cer</string>
      <key>PayloadContent</key><data>{b64}</data>
      <key>PayloadDescription</key><string>Lets this device open TableBill securely on the restaurant Wi-Fi.</string>
      <key>PayloadDisplayName</key><string>{name}</string>
      <key>PayloadIdentifier</key><string>app.tablebill.ca.{id}.cert</string>
      <key>PayloadType</key><string>com.apple.security.root</string>
      <key>PayloadUUID</key><string>{u1}</string>
      <key>PayloadVersion</key><integer>1</integer>
    </dict>
  </array>
  <key>PayloadDescription</key><string>TableBill secure Wi-Fi connection. Works only for local network addresses.</string>
  <key>PayloadDisplayName</key><string>{name}</string>
  <key>PayloadIdentifier</key><string>app.tablebill.ca.{id}</string>
  <key>PayloadOrganization</key><string>TableBill</string>
  <key>PayloadRemovalDisallowed</key><false/>
  <key>PayloadType</key><string>Configuration</string>
  <key>PayloadUUID</key><string>{u2}</string>
  <key>PayloadVersion</key><integer>1</integer>
</dict>
</plist>
"#,
        u1 = uuid("cert"),
        u2 = uuid("profile"),
    )
}

pub fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_constrained_ca_and_server_cert() {
        let (c, k) = generate("Café <Test>").unwrap();
        let ca = load(c, k).unwrap();
        assert!(ca.info.name.starts_with("TableBill Wi-Fi "));
        assert!(ca.info.name.ends_with("Café <Test>"));
        assert_eq!(ca.info.short.len(), 9);
        let cfg = server_config(&ca, &["192.168.1.20".parse().unwrap()]).unwrap();
        assert_eq!(cfg.alpn_protocols.len(), 2);
        let mc = mobileconfig(&ca);
        assert!(mc.contains("com.apple.security.root"));
        assert!(mc.contains("&lt;Test&gt;"));
    }
}
