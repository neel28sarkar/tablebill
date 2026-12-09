use super::*;
use crate::settings::PrinterKind;

fn store() -> (tempfile::TempDir, Store) {
    std::env::set_var("TABLEBILL_NO_KEYCHAIN", "1");
    let dir = tempfile::tempdir().unwrap();
    let s = match Store::open(dir.path()).unwrap() {
        OpenOutcome::Ready(s) => *s,
        OpenOutcome::NeedsRecoveryKey => panic!("fresh store needs no key"),
    };
    (dir, s)
}

fn owner(s: &Store) -> Actor {
    let r = s.setup("Chai Point", "Neel", "4821").unwrap();
    Actor {
        user_id: Some(r.user.id),
        name: r.user.name,
        role: Role::Owner,
    }
}

fn seed(s: &Store, a: &Actor) -> (DiningTable, MenuItem, MenuItem) {
    let t = s.add_tables(a, 3, 4, "T", "").unwrap().remove(0);
    let n = s
        .import_menu_csv(
            a,
            "Category,Item,Portion,Price,Veg\nMains,Paneer Butter Masala,Half,140,veg\nMains,Paneer Butter Masala,Full,240,veg\nDrinks,Masala Chai,,20,veg\n",
        )
        .unwrap();
    assert_eq!(n, 2);
    let menu = s.menu(false).unwrap();
    let pbm = menu
        .iter()
        .find(|m| m.name == "Paneer Butter Masala")
        .unwrap()
        .clone();
    let chai = menu
        .iter()
        .find(|m| m.name == "Masala Chai")
        .unwrap()
        .clone();
    assert_eq!(pbm.portions.len(), 2);
    (t, pbm, chai)
}

#[test]
fn full_service_flow() {
    let (_d, s) = store();
    let a = owner(&s);
    let (t, pbm, chai) = seed(&s, &a);

    let mut st = s.settings();
    st.features.gst_enabled = true;
    st.features.gst_rate_bp = 500;
    st.features.kot_enabled = true;
    st.features.service_charge_enabled = true;
    st.upi.vpa = "demo@tablebill".into();
    st.printing.paper_width_mm = 58;
    st.printing.bill_printer.kind = PrinterKind::Dialog;
    s.save_settings(&a, st).unwrap();

    s.add_item(&a, t.id, pbm.id, "Full", 1, "").unwrap();
    s.add_item(&a, t.id, chai.id, "", 2, "").unwrap();
    let order = s.add_item(&a, t.id, chai.id, "", 1, "").unwrap();
    assert_eq!(order.lines.len(), 2);
    assert_eq!(order.subtotal, 24_000 + 6_000);

    // Floor shows the table busy.
    let floor = s.floor().unwrap();
    assert_eq!(floor[0].amount, 30_000);
    assert_eq!(floor[0].pending_kot, 2);

    // KOT, then reduce an item: second KOT shows a cancellation.
    let k1 = s.send_kot(&a, order.id).unwrap().unwrap();
    assert!(!k1.blocks.is_empty());
    assert!(s.send_kot(&a, order.id).unwrap().is_none());
    let chai_line = order
        .lines
        .iter()
        .find(|l| l.item_name == "Masala Chai")
        .unwrap()
        .id;
    s.set_line_qty(&a, chai_line, 2).unwrap();
    let k2 = s.send_kot(&a, order.id).unwrap().unwrap();
    let text = format!("{:?}", k2.blocks);
    assert!(text.contains("CANCEL 1 x Masala Chai"), "{text}");

    // Bill with service charge.
    let bill = s
        .create_bill(
            &a,
            order.id,
            &BillOptions {
                service_charge: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(bill.subtotal, 28_000);
    assert_eq!(bill.service_charge, 1_400);
    assert_eq!(bill.cgst + bill.sgst, 1_470); // 5% of 294
    assert_eq!(bill.total, 30_900); // 308.70 rounded
    assert!(bill.number.ends_with("/0001"));
    assert!(s.open_order_for_table(t.id).unwrap().is_none());

    // Bill is locked in the database itself.
    let err = s
        .db()
        .execute("UPDATE bills SET total = 1 WHERE id = ?1", [bill.id])
        .unwrap_err();
    assert!(err.to_string().contains("cannot be changed"));
    assert!(s.db().execute("DELETE FROM bills", []).is_err());

    // Receipts.
    let r = s.bill_receipt(bill.id, true).unwrap();
    let esc = crate::escpos::encode(&r, &s.settings().printing);
    assert!(
        esc.windows(4).any(|w| w == [0x1D, b'v', b'0', 0]),
        "QR raster present"
    );
    let dup = s.bill_receipt(bill.id, true).unwrap();
    assert!(format!("{:?}", dup.blocks).contains("DUPLICATE"));
    let (name, pdf) = s.bill_pdf(bill.id).unwrap();
    assert!(name.ends_with("_Bill_26-27-0001.pdf") || name.contains("_Bill_"));
    assert!(pdf.starts_with(b"%PDF-1.4"));

    // Pay with wrong amount fails; right amount works.
    assert!(s
        .mark_paid(&a, bill.id, "upi", Some("UTR123"), Some("test"), Some(100))
        .is_err());
    let paid = s
        .mark_paid(
            &a,
            bill.id,
            "upi",
            Some("UTR123"),
            Some("test"),
            Some(30_900),
        )
        .unwrap();
    assert_eq!(paid.status, BillStatus::Paid);

    // Report.
    let from = "2000-01-01T00:00:00+00:00";
    let to = "2999-01-01T00:00:00+00:00";
    let rep = s.sales_report(from, to).unwrap();
    assert_eq!(rep.bills, 1);
    assert_eq!(rep.total, 30_900);
    assert_eq!(rep.by_mode[0].mode, "UPI");
    assert!(s.bills_csv(from, to).unwrap().contains("UTR123"));

    // Cancel (owner only) stays in records and leaves the report.
    let staff_user = s
        .save_user(&a, None, "Ravi", Role::Staff, Some("5937"), true)
        .unwrap();
    let staff = Actor {
        user_id: Some(staff_user.id),
        name: "Ravi".into(),
        role: Role::Staff,
    };
    assert!(matches!(
        s.cancel_bill(&staff, bill.id, "wrong table"),
        Err(Error::Forbidden)
    ));
    s.cancel_bill(&a, bill.id, "wrong table").unwrap();
    let rep = s.sales_report(from, to).unwrap();
    assert_eq!(rep.bills, 0);
    assert_eq!(rep.cancelled.len(), 1);
    assert!(s
        .audit_log(&a, 100)
        .unwrap()
        .iter()
        .any(|e| e.action == "bill.cancel"));
}

#[test]
fn login_and_sessions() {
    let (_d, s) = store();
    let a = owner(&s);
    assert!(s.login(a.user_id.unwrap(), "0000", "test").is_err());
    let (token, user) = s.login(a.user_id.unwrap(), "4821", "test").unwrap();
    assert_eq!(user.role, Role::Owner);
    assert_eq!(s.session(&token).unwrap().name, "Neel");
    s.logout(&token).unwrap();
    assert!(s.session(&token).is_err());
    // Cannot remove the last owner.
    assert!(s
        .save_user(&a, a.user_id, "Neel", Role::Staff, None, true)
        .is_err());
    assert!(s.setup("x", "y", "4821").is_err());
}

#[test]
fn reopen_with_recovery_key() {
    let (dir, s) = store();
    let a = owner(&s);
    seed(&s, &a);
    let key = s.recovery_key(&a, "4821").unwrap();
    drop(s);
    // Simulate a new computer: key file gone.
    std::fs::remove_file(dir.path().join("database.key")).unwrap();
    assert!(matches!(
        Store::open(dir.path()).unwrap(),
        OpenOutcome::NeedsRecoveryKey
    ));
    assert!(Store::open_with_recovery_key(dir.path(), "00000000").is_err());
    let s = Store::open_with_recovery_key(dir.path(), &key).unwrap();
    assert_eq!(s.menu(false).unwrap().len(), 2);
    assert_eq!(s.settings().business.name, "Chai Point");
}

#[test]
fn backup_and_restore() {
    let (_d, s) = store();
    let a = owner(&s);
    let mut st = s.settings();
    st.export_dir = _d.path().join("exports").to_string_lossy().to_string();
    s.save_settings(&a, st).unwrap();
    seed(&s, &a);
    let path = s.backup_now().unwrap();
    assert!(path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .contains("_TableBill-backup"));
    let item = s.menu(false).unwrap()[0].clone();
    s.delete_item(&a, item.id).unwrap();
    assert_eq!(s.menu(false).unwrap().len(), 1);
    s.restore_backup(&a, &path.file_name().unwrap().to_string_lossy())
        .unwrap();
    assert_eq!(s.menu(false).unwrap().len(), 2);
}

#[test]
fn extensions() {
    let (_d, s) = store();
    let a = owner(&s);
    let (tok, raw) = s
        .create_api_token(
            &a,
            "Razorpay",
            &["payments:write".into(), "bills:read".into()],
        )
        .unwrap();
    assert_eq!(s.auth_api_token(&raw).unwrap().id, tok.id);
    s.revoke_api_token(&a, tok.id).unwrap();
    assert!(s.auth_api_token(&raw).is_err());
    assert!(s.create_api_token(&a, "x", &["root".into()]).is_err());
    assert!(s
        .create_webhook(&a, "WA", "http://evil.com", &["bill.created".into()])
        .is_err());
    let (_w, secret) = s
        .create_webhook(
            &a,
            "WA",
            "https://example.com/wa",
            &["bill.share_requested".into()],
        )
        .unwrap();
    assert!(secret.starts_with("whsec_"));
    assert!(s.has_subscriber("bill.share_requested"));
    assert!(!s.has_subscriber("bill.paid"));
}

#[test]
fn financial_year_labels() {
    let d = |y, m, dd| chrono::NaiveDate::from_ymd_opt(y, m, dd).unwrap();
    assert_eq!(financial_year(d(2026, 12, 8)), "26-27");
    assert_eq!(financial_year(d(2027, 3, 31)), "26-27");
    assert_eq!(financial_year(d(2027, 4, 1)), "27-28");
}

fn plain_text(r: &Receipt) -> String {
    crate::receipt::render_lines(r)
        .into_iter()
        .map(|l| match l {
            crate::receipt::Rendered::Line { text, .. } => text,
            crate::receipt::Rendered::Qr(_) => "[ QR ]".into(),
            crate::receipt::Rendered::Blank => String::new(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn discounts_on_bill() {
    let (_d, s) = store();
    let a = owner(&s);
    let (t, pbm, chai) = seed(&s, &a);
    let mut st = s.settings();
    st.features.gst_enabled = true;
    st.business.gstin = "19ABCDE1234F1Z5".into();
    st.business.address_line1 = "12 Park Street".into();
    st.business.city = "Kolkata".into();
    st.business.pin = "700016".into();
    st.business.state = "West Bengal".into();
    st.business.country = "India".into();
    st.business.footer = "Thank you! Visit again".into();
    st.upi.vpa = "demo@tablebill".into();
    s.save_settings(&a, st).unwrap();

    let order = s.add_item(&a, t.id, pbm.id, "Full", 2, "").unwrap();
    let order = s.add_item(&a, t.id, chai.id, "", 3, "").unwrap_or(order);
    let pbm_line = order
        .lines
        .iter()
        .find(|l| l.item_name.starts_with("Paneer"))
        .unwrap()
        .id;
    let chai_line = order
        .lines
        .iter()
        .find(|l| l.item_name == "Masala Chai")
        .unwrap()
        .id;

    // Staff cannot discount unless allowed.
    let staff_user = s
        .save_user(&a, None, "Ravi", Role::Staff, Some("5937"), true)
        .unwrap();
    let staff = Actor {
        user_id: Some(staff_user.id),
        name: "Ravi".into(),
        role: Role::Staff,
    };
    assert!(matches!(
        s.set_line_discount(&staff, pbm_line, Discount::Percent(1_000)),
        Err(Error::Forbidden)
    ));
    assert!(s
        .set_line_discount(&a, chai_line, Discount::Amount(99_999))
        .is_err());

    s.set_line_discount(&a, pbm_line, Discount::Percent(1_000))
        .unwrap(); // 10% of 480 = 48
    s.set_line_discount(&a, chai_line, Discount::Amount(1_000))
        .unwrap(); // ₹10 off 60
    let opts = BillOptions {
        discount: Discount::Amount(5_000),
        ..Default::default()
    };
    let preview = s.preview_bill(order.id, &opts).unwrap();
    let bill = s.create_bill(&a, order.id, &opts).unwrap();
    assert_eq!(preview.total, bill.total);
    assert_eq!(bill.subtotal, 54_000);
    assert_eq!(bill.item_discount, 5_800);
    assert_eq!(bill.discount, 5_000);
    assert_eq!(bill.taxable, 43_200);
    assert_eq!(bill.cgst + bill.sgst, 2_160);
    assert_eq!(bill.total, 45_400); // 453.60 rounded to the rupee
    assert_eq!(bill.discount_label, "Discount ₹50 (10.37%)");

    let wide = s.bill_receipt(bill.id, false).unwrap();
    let w = plain_text(&wide);
    println!("---- 80 mm ----\n{w}\n");
    assert!(w.contains("Disc"));
    assert!(w.contains("10% off"));
    assert!(w.contains("Item discounts"));
    assert!(w.contains("Total discount"));

    let mut st = s.settings();
    st.printing.paper_width_mm = 58;
    s.save_settings(&a, st).unwrap();
    let narrow = plain_text(&s.bill_receipt(bill.id, false).unwrap());
    println!("---- 58 mm ----\n{narrow}\n");
    assert!(narrow.contains("Disc 10%: -48.00"));
    assert!(
        narrow.lines().all(|l| l.chars().count() <= 32),
        "fits 58 mm"
    );
    assert!(w.lines().all(|l| l.chars().count() <= 48), "fits 80 mm");
    std::fs::write("/tmp/tb_bill.pdf", s.bill_pdf(bill.id).unwrap().1).unwrap();
    let rep = s
        .sales_report("2000-01-01T00:00:00+00:00", "2999-01-01T00:00:00+00:00")
        .unwrap();
    assert_eq!(rep.item_discount, 5_800);
}
