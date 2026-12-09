//! Email a bill PDF through the restaurant's own email account (SMTP).
//! Works with Gmail / Google Workspace (app password), Microsoft 365,
//! Zoho, Hostinger and any other provider that offers SMTP.

use lettre::message::{header::ContentType, Attachment, Mailbox, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{Message, SmtpTransport, Transport};

use crate::settings::{Email, SmtpSecurity};
use crate::{Error, Result};

pub struct OutgoingMail<'a> {
    pub to: &'a str,
    pub subject: &'a str,
    pub body: &'a str,
    pub attachment_name: &'a str,
    pub attachment: Vec<u8>,
}

pub fn check_address(addr: &str) -> Result<Mailbox> {
    addr.trim()
        .parse::<Mailbox>()
        .map_err(|_| Error::invalid(format!("'{addr}' is not a valid email address")))
}

pub fn send(cfg: &Email, mail: OutgoingMail) -> Result<()> {
    if !cfg.enabled || cfg.smtp_host.trim().is_empty() {
        return Err(Error::Mail(
            "Email is not set up. Add your email account in Settings → Email".into(),
        ));
    }
    let from_addr = if cfg.from_address.trim().is_empty() {
        cfg.username.trim()
    } else {
        cfg.from_address.trim()
    };
    let from: Mailbox = format!(
        "{} <{}>",
        cfg.from_name.trim().replace(['<', '>', '"'], ""),
        from_addr
    )
    .parse()
    .or_else(|_| from_addr.parse())
    .map_err(|_| Error::Mail("The 'from' email address in Settings is not valid".into()))?;
    let to = check_address(mail.to)?;
    let pdf_type = ContentType::parse("application/pdf").expect("valid content type");
    let msg = Message::builder()
        .from(from)
        .to(to)
        .subject(mail.subject)
        .multipart(
            MultiPart::mixed()
                .singlepart(SinglePart::plain(mail.body.to_string()))
                .singlepart(
                    Attachment::new(mail.attachment_name.to_string())
                        .body(mail.attachment, pdf_type),
                ),
        )
        .map_err(|e| Error::Mail(e.to_string()))?;

    let host = cfg.smtp_host.trim();
    let builder = match cfg.security {
        SmtpSecurity::Tls => SmtpTransport::relay(host),
        SmtpSecurity::StartTls => SmtpTransport::starttls_relay(host),
    }
    .map_err(|e| Error::Mail(format!("Email server '{host}': {e}")))?;
    let port = if cfg.smtp_port != 0 {
        cfg.smtp_port
    } else if cfg.security == SmtpSecurity::Tls {
        465
    } else {
        587
    };
    let transport = builder
        .port(port)
        .credentials(Credentials::new(
            cfg.username.trim().to_string(),
            cfg.password.clone(),
        ))
        .timeout(Some(std::time::Duration::from_secs(20)))
        .build();
    transport
        .send(&msg)
        .map_err(|e| Error::Mail(format!("Sending failed: {e}")))?;
    Ok(())
}
