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
    st.business.gstin = "19ABCDE1234F1ZX".into();
    st.features.gst_rate_bp = 500;
    st.features.kot_enabled = true;
    st.features.service_charge_enabled = true;
    st.upi.vpa = "demo@tablebill".into();
    st.printing.paper_width_mm = 58;
    st.printing.bill_printer.kind = PrinterKind::Dialog;
    s.save_settings(&a, st).unwrap();

    s.add_item(&a, t.id, pbm.id, "Full", 1, "", &[]).unwrap();
    s.add_item(&a, t.id, chai.id, "", 2, "", &[]).unwrap();
    let order = s.add_item(&a, t.id, chai.id, "", 1, "", &[]).unwrap();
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
            crate::receipt::Rendered::Small(t) => t,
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
    st.business.gstin = "19ABCDE1234F1ZX".into();
    st.business.address_line1 = "12 Park Street".into();
    st.business.city = "Kolkata".into();
    st.business.pin = "700016".into();
    st.business.state = "West Bengal".into();
    st.business.country = "India".into();
    st.business.footer = "Thank you! Visit again".into();
    st.upi.vpa = "demo@tablebill".into();
    s.save_settings(&a, st).unwrap();

    let order = s.add_item(&a, t.id, pbm.id, "Full", 2, "", &[]).unwrap();
    let order = s
        .add_item(&a, t.id, chai.id, "", 3, "", &[])
        .unwrap_or(order);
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
    // Small print (the "Billing on TableBill" line) is 6 pt, which fits more
    // characters than the normal font.
    let fits = |t: &str, cols: usize, paper: u32| {
        t.lines().all(|l| {
            let small = l.contains("Billing on TableBill") || l.contains("github.io");
            l.chars().count()
                <= if small {
                    crate::receipt::small_columns(paper)
                } else {
                    cols
                }
        })
    };
    assert!(fits(&narrow, 32, 58), "fits 58 mm");
    assert!(fits(&w, 48, 80), "fits 80 mm");
    // 80 mm: one line with "|"; 58 mm: two lines, no "|".
    assert!(w.contains("Billing on TableBill | neel28sarkar.github.io/tablebill"));
    assert!(narrow.contains("Billing on TableBill\n"));
    assert!(narrow.contains("neel28sarkar.github.io/tablebill"));
    assert!(!narrow.contains("TableBill |"));
    assert_eq!(crate::receipt::small_columns(58), 37);
    assert_eq!(crate::receipt::small_columns(80), 56);
    std::fs::write(
        std::env::temp_dir().join("tb_bill.pdf"),
        s.bill_pdf(bill.id).unwrap().1,
    )
    .unwrap();
    let rep = s
        .sales_report("2000-01-01T00:00:00+00:00", "2999-01-01T00:00:00+00:00")
        .unwrap();
    assert_eq!(rep.item_discount, 5_800);
}

#[test]
fn revise_keeps_every_copy() {
    let (_d, s) = store();
    let a = owner(&s);
    let (t, pbm, chai) = seed(&s, &a);
    let mut st = s.settings();
    st.features.gst_enabled = true;
    st.business.gstin = "19ABCDE1234F1ZX".into();
    st.features.service_charge_enabled = true;
    s.save_settings(&a, st).unwrap();
    s.add_item(&a, t.id, pbm.id, "Full", 1, "", &[]).unwrap();
    let order = s.add_item(&a, t.id, chai.id, "", 3, "", &[]).unwrap();
    let b0 = s
        .create_bill(
            &a,
            order.id,
            &BillOptions {
                service_charge: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
    s.mark_paid(&a, b0.id, "cash", None, None, None).unwrap();

    // Wrong charge: remove service charge and one chai.
    let input = ReviseInput {
        lines: vec![
            ReviseLine {
                from_line: Some(0),
                item_id: None,
                portion: String::new(),
                qty: 1,
                discount: Discount::None,
            },
            ReviseLine {
                from_line: Some(1),
                item_id: None,
                portion: String::new(),
                qty: 2,
                discount: Discount::None,
            },
        ],
        discount: Discount::None,
        service_charge: false,
        customer_name: None,
        customer_phone: None,
        reason: "Guest asked to remove service charge".into(),
    };
    let staff_user = s
        .save_user(&a, None, "Ravi", Role::Staff, Some("5937"), true)
        .unwrap();
    let staff = Actor {
        user_id: Some(staff_user.id),
        name: "Ravi".into(),
        role: Role::Staff,
    };
    assert!(matches!(
        s.revise_bill(&staff, b0.id, &input),
        Err(Error::Forbidden)
    ));
    let b1 = s.revise_bill(&a, b0.id, &input).unwrap();
    assert_eq!(b1.number, b0.number);
    assert_eq!(b1.revision, 1);
    assert_eq!(b1.display_number(), format!("{} (Rev 1)", b0.number));
    assert_eq!(b1.service_charge, 0);
    assert_eq!(b1.subtotal, 24_000 + 4_000);
    assert_eq!(
        b1.status,
        BillStatus::Unpaid,
        "payment must be settled again"
    );

    // Old copy is kept, unchanged and locked.
    let versions = s.bill_versions(b1.id).unwrap();
    assert_eq!(versions.len(), 2);
    assert_eq!(versions[0].total, b0.total);
    assert_eq!(versions[0].superseded_by, Some(b1.id));
    assert!(
        s.revise_bill(&a, b0.id, &input).is_err(),
        "old copy can't be revised"
    );
    assert!(s
        .db()
        .execute(
            "UPDATE bills SET status = 'cancelled' WHERE id = ?1",
            [b0.id]
        )
        .is_err());
    let old_print = format!("{:?}", s.bill_receipt(b0.id, false).unwrap().blocks);
    assert!(old_print.contains("OLD COPY"));
    let new_print = format!("{:?}", s.bill_receipt(b1.id, false).unwrap().blocks);
    assert!(new_print.contains("REVISED BILL (Rev 1)"));

    // Lists and reports show only the latest copy.
    let from = "2000-01-01T00:00:00+00:00";
    let to = "2999-01-01T00:00:00+00:00";
    assert_eq!(s.bills(from, to, None, 100).unwrap().len(), 1);
    let rep = s.sales_report(from, to).unwrap();
    assert_eq!(rep.total, b1.total);
    assert_eq!(rep.revised_bills, 1);

    // After export: no more revisions, credit note instead.
    s.mark_paid(&a, b1.id, "upi", None, None, None).unwrap();
    s.mark_exported(&a, &[b1.id], &[], "Tally").unwrap();
    let err = s.revise_bill(&a, b1.id, &input).unwrap_err();
    assert!(err.to_string().contains("credit note"));
    assert!(s
        .create_credit_note(&a, b1.id, b1.total + 100, "too much", "upi")
        .is_err());
    let cn = s
        .create_credit_note(&a, b1.id, 10_500, "Cold food, part refund", "upi")
        .unwrap();
    assert!(cn.number.starts_with("CN/"));
    assert_eq!(cn.cgst + cn.sgst + cn.taxable, 10_500);
    assert_eq!(cn.taxable, 10_000);
    let rep = s.sales_report(from, to).unwrap();
    assert_eq!(rep.credit_note_total, 10_500);
    assert_eq!(rep.net_after_credit_notes, b1.total - 10_500);
    assert!(s.db().execute("DELETE FROM credit_notes", []).is_err());

    // Tally export of the remaining items.
    let (bills, cns) = s.export_candidates(from, to, false).unwrap();
    assert!(bills.is_empty());
    let x = crate::tally::build(&s.settings().tally, "Chai Point", &bills, &cns).unwrap();
    assert_eq!(x.vouchers, 1);
    assert!(x.xml.contains("CN/"));
}

#[test]
fn practice_data() {
    let (_d, real) = store();
    let a = owner(&real);
    let mut st = real.settings();
    st.printing.paper_width_mm = 58;
    real.save_settings(&a, st).unwrap();
    let pdir = tempfile::tempdir().unwrap();
    let p = match Store::open(pdir.path()).unwrap() {
        OpenOutcome::Ready(s) => *s,
        _ => panic!(),
    };
    p.seed_practice(&real.settings()).unwrap();
    let token = p.practice_session("test").unwrap();
    let pa = p.session(&token).unwrap();
    assert!(p.settings().practice);
    assert_eq!(p.settings().printing.paper_width_mm, 58);
    let menu = p.menu(false).unwrap();
    let t = p.tables(false).unwrap()[0].clone();
    let o = p
        .add_item(&pa, t.id, menu[0].id, &menu[0].portions[0].name, 1, "", &[])
        .unwrap();
    let b = p.create_bill(&pa, o.id, &BillOptions::default()).unwrap();
    let text = format!("{:?}", p.bill_receipt(b.id, false).unwrap().blocks);
    assert!(text.contains("PRACTICE - NOT A BILL"));
    assert!(
        real.practice_session("x").is_err(),
        "real data never allows PIN-less sign-in"
    );
}

#[test]
fn gstin_is_optional() {
    let (_d, s) = store();
    let a = owner(&s);
    let (t, _pbm, chai) = seed(&s, &a);
    // Charging GST needs a GSTIN…
    let mut st = s.settings();
    st.features.gst_enabled = true;
    assert!(s
        .save_settings(&a, st)
        .unwrap_err()
        .to_string()
        .contains("GSTIN"));
    // …but everything else works without one, and the bill is a plain BILL.
    let o = s.add_item(&a, t.id, chai.id, "", 2, "", &[]).unwrap();
    let b = s.create_bill(&a, o.id, &BillOptions::default()).unwrap();
    assert_eq!(b.cgst + b.sgst, 0);
    let text = format!("{:?}", s.bill_receipt(b.id, false).unwrap().blocks);
    assert!(text.contains("\"BILL\"") && !text.contains("TAX INVOICE") && !text.contains("GSTIN"));
}

#[test]
fn takeaway_orders() {
    let (_d, s) = store();
    let a = owner(&s);
    let (t, _pbm, chai) = seed(&s, &a);
    let mut st = s.settings();
    st.features.service_charge_enabled = true;
    st.features.service_charge_default_on = true;
    s.save_settings(&a, st).unwrap();

    let o1 = s.new_takeaway(&a).unwrap();
    let o2 = s.new_takeaway(&a).unwrap();
    assert_eq!(o1.kind, "takeaway");
    assert_eq!(o1.table_name, "Takeaway #1");
    assert_eq!(o2.table_name, "Takeaway #2");
    assert_ne!(o1.table_id, o2.table_id);
    // Takeaway slots are not tables.
    assert_eq!(s.tables(true).unwrap().len(), 3);
    let o1 = s
        .add_item(&a, o1.table_id, chai.id, "", 2, "", &[])
        .unwrap();
    let floor = s.floor().unwrap();
    assert_eq!(floor.iter().filter(|f| f.takeaway).count(), 2);

    // KOT and bill say TAKEAWAY #1; no service charge by default.
    let kot = format!("{:?}", s.send_kot(&a, o1.id).unwrap().unwrap().blocks);
    assert!(kot.contains("TAKEAWAY #1"));
    let b = s.create_bill(&a, o1.id, &BillOptions::default()).unwrap();
    assert_eq!(b.service_charge, 0);
    assert_eq!(b.order_kind, "takeaway");
    assert!(format!("{:?}", s.bill_receipt(b.id, false).unwrap().blocks).contains("TAKEAWAY #1"));
    // The freed slot is reused; the token keeps counting.
    let o3 = s.new_takeaway(&a).unwrap();
    assert_eq!(o3.table_id, o1.table_id);
    assert_eq!(o3.token, Some(3));
    // Guests decide to sit: move takeaway to a table → dine-in.
    s.add_item(&a, o2.table_id, chai.id, "", 1, "", &[])
        .unwrap();
    let moved = s.move_order(&a, o2.id, t.id).unwrap();
    assert_eq!(moved.kind, "dine_in");
    assert_eq!(moved.table_name, t.name);
    let rep = s
        .sales_report("2000-01-01T00:00:00+00:00", "2999-01-01T00:00:00+00:00")
        .unwrap();
    assert_eq!(rep.takeaway_bills, 1);
}

#[test]
fn kitchen_screen_and_devices() {
    let (_d, s) = store();
    let a = owner(&s);
    let (t, pbm, chai) = seed(&s, &a);
    // A "Kitchen" person can be created.
    let k = s
        .save_user(&a, None, "Kitchen", Role::Kitchen, Some("7788"), true)
        .unwrap();
    assert_eq!(k.role, Role::Kitchen);

    let o = s
        .add_item(&a, t.id, pbm.id, "Full", 2, "less spicy", &[])
        .unwrap();
    s.send_kot(&a, o.id).unwrap().unwrap();
    let board = s.kitchen_board().unwrap();
    assert_eq!(board.len(), 1);
    assert_eq!(board[0].place, t.name);
    assert_eq!(board[0].kot_no, 1);
    assert_eq!(board[0].lines[0].qty, 2);
    assert_eq!(board[0].lines[0].note, "less spicy");
    // An addition comes as KOT 2; a takeaway shows its number.
    s.add_item(&a, t.id, chai.id, "", 1, "", &[]).unwrap();
    s.send_kot(&a, o.id).unwrap().unwrap();
    let tk = s.new_takeaway(&a).unwrap();
    let tk = s
        .add_item(&a, tk.table_id, chai.id, "", 3, "", &[])
        .unwrap();
    s.send_kot(&a, tk.id).unwrap().unwrap();
    let board = s.kitchen_board().unwrap();
    assert_eq!(board.len(), 3);
    assert_eq!(board[1].kot_no, 2);
    assert!(board[2].takeaway && board[2].place == "Takeaway #1");
    // Ready moves it to the end; "new" brings it back.
    let r = s.set_kot_status(&a, board[0].id, "ready").unwrap();
    assert_eq!(r.status, "ready");
    assert!(r.ready_at.is_some());
    assert_eq!(s.kitchen_board().unwrap().last().unwrap().id, board[0].id);
    assert!(s.set_kot_status(&a, board[0].id, "eaten").is_err());
    // Voided orders vanish from the kitchen.
    s.void_order(&a, tk.id, "customer left").unwrap();
    assert_eq!(s.kitchen_board().unwrap().len(), 2);

    // Phones: ask, approve, remove.
    let (d, key) = s
        .request_device("Ravi phone", "UA", "192.168.1.30")
        .unwrap();
    assert_eq!(d.code.len(), 4);
    assert!(d.code.chars().all(|c| c.is_ascii_digit()));
    assert_eq!(s.device_by_key(&key).unwrap().unwrap().status, "pending");
    assert!(s.device_by_key("tbd_wrong").unwrap().is_none());
    assert!(s.device_by_key("anything").unwrap().is_none());
    let staff = Actor {
        user_id: Some(k.id),
        name: "Kitchen".into(),
        role: Role::Kitchen,
    };
    assert!(s.decide_device(&staff, d.id, true).is_err());
    s.decide_device(&a, d.id, true).unwrap();
    assert_eq!(s.device_by_key(&key).unwrap().unwrap().status, "approved");
    s.decide_device(&a, d.id, false).unwrap();
    assert_eq!(s.device_by_key(&key).unwrap().unwrap().status, "revoked");
    assert!(s.devices(&a).unwrap().is_empty());
    // Wi-Fi certificate is kept in the encrypted database.
    assert!(s.tls_authority().unwrap().is_none());
    s.set_tls_authority(None, "CERT", "KEY").unwrap();
    assert_eq!(
        s.tls_authority().unwrap().unwrap(),
        ("CERT".into(), "KEY".into())
    );
    assert!(s.set_tls_authority(Some(&staff), "X", "Y").is_err());
}

#[test]
fn forgot_pin_with_recovery_key() {
    let (_d, s) = store();
    let a = owner(&s);
    let id = a.user_id.unwrap();
    let rk = s.recovery_key(&a, "4821").unwrap();
    let (old_token, _) = s.login(id, "4821", "test").unwrap();
    // Wrong or garbled keys are refused; the PIN stays the same.
    assert!(s.reset_owner_pin(id, "AAAAAAAA-BBBBBBBB", "1234").is_err());
    let mut wrong = rk.clone();
    wrong.replace_range(0..1, if rk.starts_with('A') { "B" } else { "A" });
    assert!(s.reset_owner_pin(id, &wrong, "1234").is_err());
    assert!(s.login(id, "4821", "test").is_ok());
    // A bad new PIN is refused.
    assert!(s.reset_owner_pin(id, &rk, "12").is_err());
    // Staff cannot use it.
    let staff = s
        .save_user(&a, None, "Ravi", Role::Staff, Some("5521"), true)
        .unwrap();
    assert!(s.reset_owner_pin(staff.id, &rk, "1234").is_err());
    // The right key works (lower case and spaces are fine) and signs the owner out.
    s.reset_owner_pin(id, &format!(" {} ", rk.to_lowercase()), "778899")
        .unwrap();
    assert!(s.login(id, "4821", "test").is_err());
    assert!(s.login(id, "778899", "test").is_ok());
    assert!(s.session(&old_token).is_err());
}

#[test]
fn bill_preview_saves_nothing() {
    let (_d, s) = store();
    let a = owner(&s);
    let (t, _pbm, chai) = seed(&s, &a);
    let o = s.add_item(&a, t.id, chai.id, "", 3, "", &[]).unwrap();
    let r = s
        .bill_preview_receipt(&a, o.id, &BillOptions::default())
        .unwrap();
    let text = format!("{:?}", r.blocks);
    assert!(text.contains("Masala Chai"));
    // Nothing saved: the table is still open and the first real bill is still 0001.
    assert_eq!(s.order(o.id).unwrap().status, "open");
    let r2 = s
        .bill_preview_receipt(&a, o.id, &BillOptions::default())
        .unwrap();
    assert_eq!(
        format!("{:?}", r2.blocks).matches("/0001").count(),
        text.matches("/0001").count()
    );
    let b = s.create_bill(&a, o.id, &BillOptions::default()).unwrap();
    assert!(b.number.ends_with("0001"));
    // A billed order can't be previewed again.
    assert!(s
        .bill_preview_receipt(&a, o.id, &BillOptions::default())
        .is_err());
}

// ---------------- v0.3: bill numbers, split bill and payment, merge,
// extras, online orders, day closing, bookings ----------------

fn table_n(s: &Store, n: usize) -> DiningTable {
    s.tables(false).unwrap().remove(n)
}

#[test]
fn bill_numbers_by_month() {
    let (_d, s) = store();
    let a = owner(&s);
    let (t, _pbm, chai) = seed(&s, &a);
    let month = chrono::Local::now().format("%Y%m").to_string();
    s.add_item(&a, t.id, chai.id, "", 1, "", &[]).unwrap();
    let o = s.open_order_for_table(t.id).unwrap().unwrap();
    let b1 = s.create_bill(&a, o.id, &BillOptions::default()).unwrap();
    assert_eq!(b1.number, format!("{month}/0001"));
    s.add_item(&a, t.id, chai.id, "", 1, "", &[]).unwrap();
    let o = s.open_order_for_table(t.id).unwrap().unwrap();
    let b2 = s.create_bill(&a, o.id, &BillOptions::default()).unwrap();
    assert_eq!(b2.number, format!("{month}/0002"));

    // A prefix that would make numbers longer than GST's 16 characters is refused.
    let mut st = s.settings();
    st.numbering.prefix = "CAFE1/".into();
    st.numbering.digits = 5;
    assert!(s.save_settings(&a, st.clone()).is_err());
    st.numbering.digits = 3;
    s.save_settings(&a, st).unwrap();
    s.add_item(&a, t.id, chai.id, "", 1, "", &[]).unwrap();
    let o = s.open_order_for_table(t.id).unwrap().unwrap();
    let b3 = s.create_bill(&a, o.id, &BillOptions::default()).unwrap();
    assert_eq!(b3.number, format!("CAFE1/{month}/003"));
    assert!(b3.number.len() <= 16);

    // Financial-year and running styles still work.
    let mut st = s.settings();
    st.numbering.prefix.clear();
    st.numbering.digits = 4;
    st.numbering.style = crate::settings::NumberStyle::FinancialYear;
    s.save_settings(&a, st).unwrap();
    s.add_item(&a, t.id, chai.id, "", 1, "", &[]).unwrap();
    let o = s.open_order_for_table(t.id).unwrap().unwrap();
    let b4 = s.create_bill(&a, o.id, &BillOptions::default()).unwrap();
    assert_eq!(
        b4.number,
        format!("{}/0001", financial_year(chrono::Local::now().date_naive()))
    );
}

#[test]
fn split_bill_by_items() {
    let (_d, s) = store();
    let a = owner(&s);
    let (t, pbm, chai) = seed(&s, &a);
    s.add_item(&a, t.id, pbm.id, "Full", 2, "", &[]).unwrap();
    let o = s.add_item(&a, t.id, chai.id, "", 4, "", &[]).unwrap();
    let pbm_line = o
        .lines
        .iter()
        .find(|l| l.item_name.starts_with("Paneer"))
        .unwrap()
        .id;
    let chai_line = o
        .lines
        .iter()
        .find(|l| l.item_name == "Masala Chai")
        .unwrap()
        .id;
    // ₹40 off the 4 chais, shared across both bills.
    s.set_line_discount(&a, chai_line, Discount::Amount(4_000))
        .unwrap();

    let first = BillOptions {
        items: Some(vec![
            SplitItem {
                line_id: pbm_line,
                qty: 1,
            },
            SplitItem {
                line_id: chai_line,
                qty: 1,
            },
        ]),
        ..Default::default()
    };
    let preview = s.preview_bill(o.id, &first).unwrap();
    let b1 = s.create_bill(&a, o.id, &first).unwrap();
    assert_eq!(b1.total, preview.total);
    assert_eq!(b1.split_part, 1);
    assert_eq!(b1.subtotal, 24_000 + 2_000);
    assert_eq!(b1.item_discount, 1_000);
    // The table is still open with what is left.
    let o = s.order(o.id).unwrap();
    assert_eq!(o.status, "open");
    assert_eq!(o.bills.len(), 1);
    assert_eq!(o.subtotal, 24_000 + 3 * 2_000 - 3_000);
    let fl = s.floor().unwrap();
    let tile = fl.iter().find(|x| x.table.id == t.id).unwrap();
    assert!(tile.part_billed);
    assert_eq!(tile.items, 4);
    // Can't reduce below what's billed, nor bill more than is left.
    assert!(s.set_line_qty(&a, pbm_line, 0).is_err());
    let too_many = BillOptions {
        items: Some(vec![SplitItem {
            line_id: pbm_line,
            qty: 2,
        }]),
        ..Default::default()
    };
    assert!(s.create_bill(&a, o.id, &too_many).is_err());

    // The rest: everything left, the table is freed.
    let b2 = s.create_bill(&a, o.id, &BillOptions::default()).unwrap();
    assert_eq!(b2.split_part, 2);
    assert_eq!(b2.item_discount, 3_000);
    assert_eq!(b1.item_discount + b2.item_discount, 4_000);
    assert_ne!(b1.number, b2.number);
    assert_eq!(s.order(o.id).unwrap().status, "billed");
    assert!(s.open_order_for_table(t.id).unwrap().is_none());
    let text = plain_text(&s.bill_receipt(b2.id, false).unwrap());
    assert!(text.contains("Split bill 2"), "{text}");
}

#[test]
fn split_payment() {
    let (_d, s) = store();
    let a = owner(&s);
    let (t, pbm, _chai) = seed(&s, &a);
    let o = s.add_item(&a, t.id, pbm.id, "Full", 5, "", &[]).unwrap();
    let b = s.create_bill(&a, o.id, &BillOptions::default()).unwrap();
    assert_eq!(b.total, 120_000);
    let part = |mode: &str, amount: Paise| PaymentPart {
        mode: mode.into(),
        amount,
        reference: String::new(),
    };
    // Must add up exactly.
    let e = s
        .pay_split(&a, b.id, vec![part("cash", 50_000), part("upi", 60_000)])
        .unwrap_err();
    assert!(e.to_string().contains("add up"), "{e}");
    let paid = s
        .pay_split(&a, b.id, vec![part("cash", 50_000), part("upi", 70_000)])
        .unwrap();
    assert_eq!(paid.payment_mode.as_deref(), Some("split"));
    assert_eq!(paid.payments.len(), 2);
    // Paid once only.
    assert!(s.pay_split(&a, b.id, vec![part("card", 120_000)]).is_err());
    let text = plain_text(&s.bill_receipt(b.id, false).unwrap());
    assert!(
        text.contains("Cash") && text.contains("500.00") && text.contains("700.00"),
        "{text}"
    );

    let rep = s
        .sales_report("2000-01-01T00:00:00+00:00", "2999-01-01T00:00:00+00:00")
        .unwrap();
    assert_eq!(rep.split_payments, 1);
    let cash = rep.by_mode.iter().find(|m| m.mode == "CASH").unwrap();
    let upi = rep.by_mode.iter().find(|m| m.mode == "UPI").unwrap();
    assert_eq!((cash.amount, upi.amount), (50_000, 70_000));

    // Tally: one voucher with two paying ledgers that balances; daily mode splits it.
    let mut cfg = s.settings().tally;
    let x = crate::tally::build(&cfg, "Chai Point", std::slice::from_ref(&paid), &[]).unwrap();
    assert!(x.xml.contains("Cash") && x.xml.contains("UPI Receipts"));
    cfg.voucher_mode = "daily".into();
    let x = crate::tally::build(&cfg, "Chai Point", &[paid], &[]).unwrap();
    assert_eq!(x.bill_ids.len(), 1);
    assert_eq!(x.vouchers, 2);
}

#[test]
fn merge_tables() {
    let (_d, s) = store();
    let a = owner(&s);
    let (t1, pbm, chai) = seed(&s, &a);
    let t2 = table_n(&s, 1);
    s.set_guests(&a, t1.id, Some(2)).unwrap();
    s.add_item(&a, t1.id, pbm.id, "Half", 1, "", &[]).unwrap();
    s.set_guests(&a, t2.id, Some(3)).unwrap();
    let o2 = s.add_item(&a, t2.id, chai.id, "", 2, "", &[]).unwrap();
    s.send_kot(&a, o2.id).unwrap();
    let o1 = s.open_order_for_table(t1.id).unwrap().unwrap();
    let merged = s.merge_orders(&a, o2.id, o1.id).unwrap();
    assert_eq!(merged.lines.len(), 2);
    assert_eq!(merged.guests, Some(5));
    assert_eq!(merged.subtotal, 14_000 + 4_000);
    // What the kitchen already had stays sent.
    assert!(merged.lines.iter().any(|l| l.kot_qty == 2));
    assert!(s.open_order_for_table(t2.id).unwrap().is_none());
    assert!(s.merge_orders(&a, o1.id, o1.id).is_err());
}

#[test]
fn extras_on_items() {
    let (_d, s) = store();
    let a = owner(&s);
    let (t, pbm, _chai) = seed(&s, &a);
    let mut cat = s
        .categories(false)
        .unwrap()
        .into_iter()
        .find(|c| c.name == "Mains")
        .unwrap();
    cat.addons = vec![Addon {
        name: "Extra butter".into(),
        price: 3_000,
    }];
    s.save_category(&a, &cat).unwrap();
    let mut item = pbm.clone();
    item.addons = vec![Addon {
        name: "Extra paneer".into(),
        price: 6_000,
    }];
    s.save_item(&a, &item).unwrap();
    // Twice the same name is refused.
    item.addons.push(Addon {
        name: "extra paneer".into(),
        price: 1,
    });
    assert!(s.save_item(&a, &item).is_err());

    let both = vec!["Extra paneer".to_string(), "Extra butter".to_string()];
    s.add_item(&a, t.id, pbm.id, "Full", 1, "", &both).unwrap();
    s.add_item(&a, t.id, pbm.id, "Full", 1, "", &both).unwrap();
    let o = s.add_item(&a, t.id, pbm.id, "Full", 1, "", &[]).unwrap();
    assert_eq!(o.lines.len(), 2, "same extras merge into one line");
    let l = o.lines.iter().find(|l| !l.addons.is_empty()).unwrap();
    assert_eq!(l.qty, 2);
    assert_eq!(l.unit_price, 24_000 + 6_000 + 3_000);
    assert_eq!(
        l.display_name(),
        "Paneer Butter Masala (Full) + Extra paneer, Extra butter"
    );
    assert!(s
        .add_item(&a, t.id, pbm.id, "Full", 1, "", &["Olives".into()])
        .is_err());

    let k = s.send_kot(&a, o.id).unwrap().unwrap();
    let kt = plain_text(&k);
    assert!(kt.contains("Extra paneer"), "{kt}");
    let b = s.create_bill(&a, o.id, &BillOptions::default()).unwrap();
    assert_eq!(b.subtotal, 2 * 33_000 + 24_000);
    let bt = plain_text(&s.bill_receipt(b.id, false).unwrap());
    assert!(bt.contains("+ Extra paneer"), "{bt}");
    let rep = s
        .sales_report("2000-01-01T00:00:00+00:00", "2999-01-01T00:00:00+00:00")
        .unwrap();
    let x = rep
        .addons
        .iter()
        .find(|x| x.name == "Extra paneer")
        .unwrap();
    assert_eq!((x.qty, x.amount), (2, 12_000));
}

#[test]
fn online_orders() {
    let (_d, s) = store();
    let a = owner(&s);
    let (_t, pbm, chai) = seed(&s, &a);
    // Off by default.
    assert!(s.new_online_order(&a, "Swiggy", "1234").is_err());
    let mut st = s.settings();
    st.features.online_orders = true;
    st.features.online_platforms[0].commission_bp = 2_000;
    s.save_settings(&a, st).unwrap();

    let o = s.new_online_order(&a, "swiggy", "#1234").unwrap();
    assert_eq!(o.table_name, "Swiggy #1234");
    assert_eq!(o.source, "Swiggy");
    assert!(
        s.new_online_order(&a, "Swiggy", "1234").is_err(),
        "no duplicates"
    );
    assert!(
        s.new_online_order(&a, "Uber Eats", "9").is_err(),
        "unknown platform"
    );
    s.add_item(&a, o.table_id, chai.id, "", 2, "", &[]).unwrap();
    let fl = s.floor().unwrap();
    assert!(fl
        .iter()
        .any(|x| x.source == "Swiggy" && x.table.section == "Online"));
    let b = s.create_bill(&a, o.id, &BillOptions::default()).unwrap();
    assert_eq!(b.source, "Swiggy");
    let b = s
        .mark_paid(&a, b.id, "online", Some("Swiggy #1234"), None, None)
        .unwrap();
    let text = plain_text(&s.bill_receipt(b.id, false).unwrap());
    assert!(text.contains("PAID ONLINE - SWIGGY #1234"), "{text}");

    // A connector sends a whole order: menu items by code / name, plus an unknown item.
    let input: crate::store::online::OnlineOrderInput = serde_json::from_value(json!({
        "platform": "Zomato",
        "order_ref": "Z-77",
        "items": [
            { "item_id": pbm.id, "portion": "Half", "qty": 1 },
            { "name": "masala chai", "qty": 1 },
            { "name": "Gulab Jamun", "price": 6000, "qty": 2 }
        ],
        "bill_now": true
    }))
    .unwrap();
    let r = s.import_online_order(&a, &input).unwrap();
    let bill = r.bill.unwrap();
    assert_eq!(bill.subtotal, 14_000 + 2_000 + 12_000);
    assert_eq!(bill.status, BillStatus::Paid);
    // A bad item stops the whole order before anything is saved.
    let bad: crate::store::online::OnlineOrderInput = serde_json::from_value(json!({
        "platform": "Zomato", "order_ref": "Z-78", "items": [{ "item_id": 99999, "qty": 1 }]
    }))
    .unwrap();
    assert!(s.import_online_order(&a, &bad).is_err());
    assert!(s.new_online_order(&a, "Zomato", "Z-78").is_ok());

    let rep = s
        .sales_report("2000-01-01T00:00:00+00:00", "2999-01-01T00:00:00+00:00")
        .unwrap();
    let sw = rep.by_source.iter().find(|x| x.source == "Swiggy").unwrap();
    assert_eq!(sw.commission, crate::money::percent_of(sw.amount, 2_000));
    assert_eq!(rep.by_source.len(), 2);
    assert_eq!(rep.takeaway_bills, 0);
}

#[test]
fn day_closing() {
    let (_d, s) = store();
    let a = owner(&s);
    let (t, pbm, chai) = seed(&s, &a);
    let day = s.business_day();
    s.set_opening_cash(&a, 100_000).unwrap();
    let o = s.add_item(&a, t.id, pbm.id, "Full", 1, "", &[]).unwrap();
    let b1 = s.create_bill(&a, o.id, &BillOptions::default()).unwrap();
    s.mark_paid(&a, b1.id, "cash", None, None, None).unwrap();
    let o = s.add_item(&a, t.id, chai.id, "", 5, "", &[]).unwrap();
    let b2 = s.create_bill(&a, o.id, &BillOptions::default()).unwrap();
    s.pay_split(
        &a,
        b2.id,
        vec![
            PaymentPart {
                mode: "cash".into(),
                amount: 4_000,
                reference: String::new(),
            },
            PaymentPart {
                mode: "upi".into(),
                amount: 6_000,
                reference: String::new(),
            },
        ],
    )
    .unwrap();
    s.cash_move(&a, "out", 15_000, "Milk").unwrap();
    s.cash_move(&a, "in", 5_000, "Change from bank").unwrap();
    assert!(s.cash_move(&a, "out", 100, "").is_err());
    // One table still open.
    s.add_item(&a, table_n(&s, 1).id, chai.id, "", 1, "", &[])
        .unwrap();

    let d = s.day_summary(&day).unwrap();
    assert_eq!(d.sales.bills, 2);
    assert_eq!(d.sales.total, 24_000 + 10_000);
    assert_eq!(d.cash_sales, 24_000 + 4_000);
    assert_eq!(d.expected_cash, 100_000 + 28_000 + 5_000 - 15_000);
    assert_eq!(d.open_orders, 1);
    assert!(!d.sales.by_hour.is_empty());
    assert_eq!(d.sales.first_bill, b1.number);
    assert_eq!(d.sales.last_bill, b2.number);

    // Staff can't close the day; the owner must count the cash.
    let staff = Actor {
        user_id: None,
        name: "Ravi".into(),
        role: Role::Staff,
    };
    assert!(s.close_day(&staff, &day, Some(0), "").is_err());
    assert!(s.close_day(&a, &day, None, "").is_err());
    let closed = s.close_day(&a, &day, Some(117_000), "₹10 short").unwrap();
    let c = closed.closed.clone().unwrap();
    assert_eq!(c.difference, -1_000);
    assert_eq!(c.total, 34_000);
    assert!(s.close_day(&a, &day, Some(1), "").is_err(), "closed once");
    assert!(
        s.cash_move(&a, "in", 100, "late").is_err(),
        "no changes after closing"
    );
    let z = plain_text(&s.day_receipt(&day).unwrap());
    for want in [
        "DAY CLOSING",
        "TOTAL SALES",
        "340.00",
        "SHORT",
        "-10.00",
        "Hour by hour",
        "STILL OPEN",
    ] {
        assert!(z.contains(want), "{want} missing:\n{z}");
    }
    assert_eq!(s.day_closings(10).unwrap().len(), 1);
    // Reopen (owner, with a reason), then it can be closed again.
    assert!(s.reopen_day(&a, &day, "").is_err());
    s.reopen_day(&a, &day, "Late bill").unwrap();
    s.close_day(&a, &day, Some(118_000), "").unwrap();

    // Day bounds: 4 am to 4 am.
    let (from, to) = s.day_bounds("2026-12-09").unwrap();
    assert!(from.starts_with("2026-12-09T04:00:00"), "{from}");
    assert!(to.starts_with("2026-12-10T04:00:00"), "{to}");
}

#[test]
fn table_bookings() {
    let (_d, s) = store();
    let a = owner(&s);
    let (t, _pbm, _chai) = seed(&s, &a);
    let soon = (chrono::Local::now() + chrono::Duration::minutes(60))
        .format("%Y-%m-%dT%H:%M")
        .to_string();
    let mut r = Reservation {
        id: 0,
        name: "Sharma".into(),
        phone: "98300 12345".into(),
        guests: 4,
        at: soon.clone(),
        table_id: Some(t.id),
        table_name: None,
        note: "Birthday".into(),
        status: String::new(),
        created_at: String::new(),
        created_by: None,
    };
    assert!(s.save_reservation(&a, &r).is_err(), "off by default");
    let mut st = s.settings();
    st.features.reservations = true;
    s.save_settings(&a, st).unwrap();
    let saved = s.save_reservation(&a, &r).unwrap();
    assert_eq!(saved.status, "booked");
    assert_eq!(saved.table_name.as_deref(), Some(t.name.as_str()));
    // Same table within 90 minutes: refused.
    r.name = "Gupta".into();
    let e = s.save_reservation(&a, &r).unwrap_err();
    assert!(e.to_string().contains("already booked"), "{e}");
    // The floor shows the booking on the free table.
    let fl = s.floor().unwrap();
    let tile = fl.iter().find(|x| x.table.id == t.id).unwrap();
    assert_eq!(
        tile.booking.as_ref().map(|b| b.name.as_str()),
        Some("Sharma")
    );
    assert_eq!(s.reservations(&soon[..10]).unwrap().len(), 1);
    // Seat them: the table opens with 4 guests.
    let o = s.seat_reservation(&a, saved.id, None).unwrap();
    assert_eq!(o.guests, Some(4));
    assert_eq!(s.reservation(saved.id).unwrap().status, "seated");
    assert!(s.seat_reservation(&a, saved.id, None).is_err());
    // Cancel another.
    r.table_id = None;
    let other = s.save_reservation(&a, &r).unwrap();
    assert_eq!(
        s.set_reservation_status(&a, other.id, "no_show")
            .unwrap()
            .status,
        "no_show"
    );
}

#[test]
fn backup_at_closing_time() {
    use chrono::{NaiveDate, NaiveTime};
    let at = NaiveTime::from_hms_opt(23, 0, 0).unwrap();
    let t = |d: u32, h: u32, m: u32| {
        NaiveDate::from_ymd_opt(2026, 12, d)
            .unwrap()
            .and_hms_opt(h, m, 0)
            .unwrap()
    };
    // Never backed up: due.
    assert!(crate::store::backup_due(None, t(10, 9, 0), at));
    // Backed up last night at 23:00, now 22:59: not due yet.
    assert!(!crate::store::backup_due(
        Some(t(9, 23, 0)),
        t(10, 22, 59),
        at
    ));
    // 23:00 comes: due.
    assert!(crate::store::backup_due(
        Some(t(9, 23, 0)),
        t(10, 23, 0),
        at
    ));
    // PC was off at 23:00; opened next morning: due (catch-up).
    assert!(crate::store::backup_due(
        Some(t(9, 23, 0)),
        t(11, 9, 30),
        at
    ));
    // Already caught up this morning: not due again until 23:00.
    assert!(!crate::store::backup_due(
        Some(t(11, 9, 31)),
        t(11, 15, 0),
        at
    ));
    // A closing time after midnight (01:30) works the same way.
    let late = NaiveTime::from_hms_opt(1, 30, 0).unwrap();
    assert!(!crate::store::backup_due(
        Some(t(10, 1, 31)),
        t(10, 23, 59),
        late
    ));
    assert!(crate::store::backup_due(
        Some(t(10, 1, 31)),
        t(11, 1, 30),
        late
    ));
}
