/* TableBill: if the screens can't start (Internet Explorer, or a very old
   Chrome/Firefox, as on many Windows 7 PCs), say which browser to use instead
   of showing a blank page. Plain old JavaScript on purpose, so it runs
   everywhere. */
(function () {
  function show() {
    var app = document.getElementById('app');
    if (!app || app.childNodes.length > 0) return;
    app.innerHTML =
      '<div style="font:16px/1.5 Segoe UI,Arial,sans-serif;max-width:560px;margin:60px auto;padding:24px;' +
      'border:1px solid #ccc;border-radius:10px;background:#fff;color:#222">' +
      '<h2 style="margin-top:0">TableBill needs a newer browser</h2>' +
      '<p>This browser is too old for TableBill. Open the same address in one of these:</p>' +
      '<ul><li><b>Google Chrome</b> 109 or newer (the last version for Windows 7 and 8 is 109)</li>' +
      '<li><b>Mozilla Firefox</b> 115 or newer</li>' +
      '<li><b>Microsoft Edge</b> 109 or newer</li></ul>' +
      '<p>Address: <b>' + String(location.href).replace(/[<>&"]/g, '') + '</b></p>' +
      '<p style="color:#666;font-size:14px">Internet Explorer cannot run TableBill.</p></div>';
  }
  setTimeout(show, 6000);
})();
