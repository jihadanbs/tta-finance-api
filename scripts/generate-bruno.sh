#!/usr/bin/env bash
set -euo pipefail

ROOT="bruno"
rm -rf "$ROOT"

mkdir -p \
  "$ROOT/environments" \
  "$ROOT/assets" \
  "$ROOT/00-Auth" \
  "$ROOT/01-Case1-DirectTopup" \
  "$ROOT/02-Case2-AdvanceRequest" \
  "$ROOT/03-Case3-Reimbursement" \
  "$ROOT/04-Receipts-SignedURL"

# generate valid 1x1 PNG assets for multipart uploads (safe to replace with real images anytime)
PNG_B64="iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII="
for f in transfer-proof.png damage-photo.png receipt-1.png receipt-2.png; do
  printf '%s' "$PNG_B64" | base64 -d > "$ROOT/assets/$f"
done

cat << 'EOF' > "$ROOT/bruno.json"
{
  "version": "1",
  "name": "tta-finance-api",
  "type": "collection",
  "ignore": [
    "node_modules",
    ".git"
  ]
}
EOF

cat << 'EOF' > "$ROOT/environments/local.bru"
vars {
  base_url: http://127.0.0.1:8082
  admin_token: 
  hrd_token: 
  finance_token: 
  ob_token: 
  custodian_token: 
  ob_user_id: 
  custodian_user_id: 
  c1_allocation_id: 
  c1_client_tx_id: 
  c1_tx_id: 
  c1_receipt_id: 
  c2_allocation_id: 
  c2_client_tx_id: 
  c2_tx_id: 
  c2_receipt_id: 
  c3_allocation_id: 
  c3_client_tx1_id: 
  c3_tx1_id: 
  c3_client_tx2_id: 
  c3_tx2_id: 
  c3_receipt_id: 
  signed_url: 
}
EOF

# 00 - AUTH & SETUP
cat << 'EOF' > "$ROOT/00-Auth/folder.bru"
meta {
  name: 00 - Auth & Setup
  seq: 1
}
EOF

cat << 'EOF' > "$ROOT/00-Auth/01-health.bru"
meta {
  name: 01 - Health Check
  type: http
  seq: 1
}

get {
  url: {{base_url}}/health
  body: none
  auth: none
}

tests {
  test("status 200", function() {
    expect(res.getStatus()).to.equal(200);
  });
}
EOF

cat << 'EOF' > "$ROOT/00-Auth/02-login-admin.bru"
meta {
  name: 02 - Login Admin
  type: http
  seq: 2
}

post {
  url: {{base_url}}/api/v1/auth/login
  body: json
  auth: none
}

body:json {
  {
    "email": "admin@tta.local",
    "password": "password123"
  }
}

script:post-response {
  const data = res.getBody();
  if (data && data.access_token) {
    bru.setEnvVar("admin_token", data.access_token);
  }
}

tests {
  test("login admin 200", function() {
    expect(res.getStatus()).to.equal(200);
    expect(res.getBody().user.role).to.equal("admin");
  });
}
EOF

cat << 'EOF' > "$ROOT/00-Auth/03-login-hrd.bru"
meta {
  name: 03 - Login HRD (Edward Baragas)
  type: http
  seq: 3
}

post {
  url: {{base_url}}/api/v1/auth/login
  body: json
  auth: none
}

body:json {
  {
    "email": "hrd@tta.local",
    "password": "password123"
  }
}

script:post-response {
  const data = res.getBody();
  if (data && data.access_token) {
    bru.setEnvVar("hrd_token", data.access_token);
  }
}

tests {
  test("login hrd 200", function() {
    expect(res.getStatus()).to.equal(200);
    expect(res.getBody().user.role).to.equal("hrd");
  });
}
EOF

cat << 'EOF' > "$ROOT/00-Auth/04-login-finance.bru"
meta {
  name: 04 - Login Finance (Nisa)
  type: http
  seq: 4
}

post {
  url: {{base_url}}/api/v1/auth/login
  body: json
  auth: none
}

body:json {
  {
    "email": "finance@tta.local",
    "password": "password123"
  }
}

script:post-response {
  const data = res.getBody();
  if (data && data.access_token) {
    bru.setEnvVar("finance_token", data.access_token);
  }
}

tests {
  test("login finance 200", function() {
    expect(res.getStatus()).to.equal(200);
    expect(res.getBody().user.role).to.equal("finance");
  });
}
EOF

cat << 'EOF' > "$ROOT/00-Auth/05-login-ob.bru"
meta {
  name: 05 - Login OB (Sopian Hadi)
  type: http
  seq: 5
}

post {
  url: {{base_url}}/api/v1/auth/login
  body: json
  auth: none
}

body:json {
  {
    "email": "ob@tta.local",
    "password": "password123"
  }
}

script:post-response {
  const data = res.getBody();
  if (data && data.access_token) {
    bru.setEnvVar("ob_token", data.access_token);
  }
  if (data && data.user && data.user.id) {
    bru.setEnvVar("ob_user_id", data.user.id);
  }
}

tests {
  test("login ob 200", function() {
    expect(res.getStatus()).to.equal(200);
    expect(res.getBody().user.role).to.equal("ob");
  });
}
EOF

cat << 'EOF' > "$ROOT/00-Auth/06-login-custodian.bru"
meta {
  name: 06 - Login Custodian (Paino)
  type: http
  seq: 6
}

post {
  url: {{base_url}}/api/v1/auth/login
  body: json
  auth: none
}

body:json {
  {
    "email": "custodian@tta.local",
    "password": "password123"
  }
}

script:post-response {
  const data = res.getBody();
  if (data && data.access_token) {
    bru.setEnvVar("custodian_token", data.access_token);
  }
  if (data && data.user && data.user.id) {
    bru.setEnvVar("custodian_user_id", data.user.id);
  }
}

tests {
  test("login custodian 200", function() {
    expect(res.getStatus()).to.equal(200);
    expect(res.getBody().user.role).to.equal("custodian");
  });
}
EOF

cat << 'EOF' > "$ROOT/00-Auth/07-me-ob.bru"
meta {
  name: 07 - Cek Profil OB (/me)
  type: http
  seq: 7
}

get {
  url: {{base_url}}/api/v1/auth/me
  body: none
  auth: bearer
}

auth:bearer {
  token: {{ob_token}}
}

tests {
  test("profile ob 200", function() {
    expect(res.getStatus()).to.equal(200);
    expect(res.getBody().email).to.equal("ob@tta.local");
  });
}
EOF

# 01 - CASE 1: DIRECT TOPUP (Finance langsung kasih dana -> Custodian -> OB)
cat << 'EOF' > "$ROOT/01-Case1-DirectTopup/folder.bru"
meta {
  name: 01 - Case 1 (Direct Topup)
  seq: 2
}
EOF

cat << 'EOF' > "$ROOT/01-Case1-DirectTopup/01-finance-create-direct-topup.bru"
meta {
  name: 01 - Finance Buat Direct Topup
  type: http
  seq: 1
}

post {
  url: {{base_url}}/api/v1/allocations
  body: json
  auth: bearer
}

auth:bearer {
  token: {{finance_token}}
}

body:json {
  {
    "flow_type": "direct_topup",
    "period_type": "weekly",
    "assigned_to": "{{ob_user_id}}",
    "custodian_id": "{{custodian_user_id}}",
    "requested_amount": "300000.00",
    "purpose": "Dana operasional rutin mingguan kantor"
  }
}

script:post-response {
  const data = res.getBody();
  if (res.getStatus() === 201 && data && data.id) {
    bru.setEnvVar("c1_allocation_id", data.id);
  }
}

tests {
  test("created as approved", function() {
    expect(res.getStatus()).to.equal(201);
    expect(res.getBody().flow_type).to.equal("direct_topup");
    expect(res.getBody().status).to.equal("approved");
    expect(Number(res.getBody().approved_amount)).to.equal(300000);
  });
}
EOF

cat << 'EOF' > "$ROOT/01-Case1-DirectTopup/02-guard-disburse-without-proof-409.bru"
meta {
  name: 02 - [Guard] Disburse Tanpa Bukti TF (409)
  type: http
  seq: 2
}

post {
  url: {{base_url}}/api/v1/allocations/{{c1_allocation_id}}/disburse
  body: json
  auth: bearer
}

auth:bearer {
  token: {{finance_token}}
}

body:json {
  {
    "note": "Harusnya ditolak karena belum upload transfer_proof"
  }
}

tests {
  test("blocked 409 without transfer_proof", function() {
    expect(res.getStatus()).to.equal(409);
  });
}
EOF

cat << 'EOF' > "$ROOT/01-Case1-DirectTopup/03-finance-upload-transfer-proof.bru"
meta {
  name: 03 - Finance Upload Bukti TF (transfer_proof)
  type: http
  seq: 3
}

post {
  url: {{base_url}}/api/v1/receipts/allocations/{{c1_allocation_id}}?kind=transfer_proof
  body: multipartForm
  auth: bearer
}

params:query {
  kind: transfer_proof
}

auth:bearer {
  token: {{finance_token}}
}

body:multipart-form {
  file: @file(assets/transfer-proof.png)
}

tests {
  test("transfer_proof uploaded 201", function() {
    expect(res.getStatus()).to.equal(201);
    expect(res.getBody().kind).to.equal("transfer_proof");
  });
}
EOF

cat << 'EOF' > "$ROOT/01-Case1-DirectTopup/04-finance-disburse.bru"
meta {
  name: 04 - Finance Disburse Dana ke Custodian
  type: http
  seq: 4
}

post {
  url: {{base_url}}/api/v1/allocations/{{c1_allocation_id}}/disburse
  body: json
  auth: bearer
}

auth:bearer {
  token: {{finance_token}}
}

body:json {
  {
    "custodian_id": "{{custodian_user_id}}",
    "note": "Sudah ditransfer ke rekening Pak Paino"
  }
}

tests {
  test("disbursed 200", function() {
    expect(res.getStatus()).to.equal(200);
    expect(res.getBody().status).to.equal("disbursed");
  });
}
EOF

cat << 'EOF' > "$ROOT/01-Case1-DirectTopup/05-custodian-handover-cash.bru"
meta {
  name: 05 - Custodian Serahkan Cash ke OB (handover)
  type: http
  seq: 5
}

post {
  url: {{base_url}}/api/v1/allocations/{{c1_allocation_id}}/handover
  body: json
  auth: bearer
}

auth:bearer {
  token: {{custodian_token}}
}

body:json {
  {
    "note": "Uang cash Rp300.000 diserahkan ke Sopian Hadi"
  }
}

tests {
  test("handover recorded 200", function() {
    expect(res.getStatus()).to.equal(200);
    expect(res.getBody().cash_handed_over_at).to.not.be.null;
  });
}
EOF

cat << 'EOF' > "$ROOT/01-Case1-DirectTopup/06-ob-create-expense.bru"
meta {
  name: 06 - OB Catat Pengeluaran (Galon)
  type: http
  seq: 6
}

post {
  url: {{base_url}}/api/v1/transactions
  body: json
  auth: bearer
}

auth:bearer {
  token: {{ob_token}}
}

body:json {
  {
    "allocation_id": "{{c1_allocation_id}}",
    "client_tx_id": "{{c1_client_tx_id}}",
    "tx_type": "out",
    "category": "galon",
    "amount": "45000.00",
    "description": "Beli 2 galon Aqua + tip antar"
  }
}

script:pre-request {
  function uuidv4() {
    return "xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx".replace(/[xy]/g, (c) => {
      const r = (Math.random() * 16) | 0;
      const v = c === "x" ? r : (r & 0x3) | 0x8;
      return v.toString(16);
    });
  }
  bru.setEnvVar("c1_client_tx_id", uuidv4());
}

script:post-response {
  const data = res.getBody();
  if ((res.getStatus() === 200 || res.getStatus() === 201) && data && data.id) {
    bru.setEnvVar("c1_tx_id", data.id);
  }
}

tests {
  test("transaction created 201", function() {
    expect(res.getStatus()).to.equal(201);
    expect(res.getBody().status).to.equal("pending");
  });
}
EOF

cat << 'EOF' > "$ROOT/01-Case1-DirectTopup/07-ob-replay-same-client-tx-id.bru"
meta {
  name: 07 - [Idempotency] Replay client_tx_id Sama (200)
  type: http
  seq: 7
}

post {
  url: {{base_url}}/api/v1/transactions
  body: json
  auth: bearer
}

auth:bearer {
  token: {{ob_token}}
}

body:json {
  {
    "allocation_id": "{{c1_allocation_id}}",
    "client_tx_id": "{{c1_client_tx_id}}",
    "tx_type": "out",
    "category": "galon",
    "amount": "45000.00",
    "description": "Beli 2 galon Aqua + tip antar"
  }
}

tests {
  test("idempotent replay returns 200 with same id", function() {
    expect(res.getStatus()).to.equal(200);
    expect(res.getBody().id).to.equal(bru.getEnvVar("c1_tx_id"));
  });
}
EOF

cat << 'EOF' > "$ROOT/01-Case1-DirectTopup/08-ob-upload-purchase-receipt.bru"
meta {
  name: 08 - OB Upload Nota Pembelian
  type: http
  seq: 8
}

post {
  url: {{base_url}}/api/v1/receipts/transactions/{{c1_tx_id}}
  body: multipartForm
  auth: bearer
}

auth:bearer {
  token: {{ob_token}}
}

body:multipart-form {
  file: @file(assets/receipt-1.png)
}

script:post-response {
  const data = res.getBody();
  if (res.getStatus() === 201 && data && data.id) {
    bru.setEnvVar("c1_receipt_id", data.id);
  }
}

tests {
  test("purchase receipt uploaded 201", function() {
    expect(res.getStatus()).to.equal(201);
    expect(res.getBody().kind).to.equal("purchase_receipt");
  });
}
EOF

cat << 'EOF' > "$ROOT/01-Case1-DirectTopup/09-finance-verify-expense.bru"
meta {
  name: 09 - Finance Verifikasi Pengeluaran
  type: http
  seq: 9
}

post {
  url: {{base_url}}/api/v1/transactions/{{c1_tx_id}}/verify
  body: json
  auth: bearer
}

auth:bearer {
  token: {{finance_token}}
}

body:json {
  {
    "decision": "approved",
    "note": "Nota galon sesuai nominal"
  }
}

tests {
  test("transaction verified 200", function() {
    expect(res.getStatus()).to.equal(200);
    expect(res.getBody().status).to.equal("approved");
  });
}
EOF

cat << 'EOF' > "$ROOT/01-Case1-DirectTopup/10-summary-case1.bru"
meta {
  name: 10 - Cek Saldo Akhir Case 1
  type: http
  seq: 10
}

get {
  url: {{base_url}}/api/v1/transactions/allocations/{{c1_allocation_id}}/summary
  body: none
  auth: bearer
}

auth:bearer {
  token: {{finance_token}}
}

tests {
  test("balance is 255000", function() {
    expect(res.getStatus()).to.equal(200);
    expect(Number(res.getBody().disbursed_amount)).to.equal(300000);
    expect(Number(res.getBody().approved_out)).to.equal(45000);
    expect(Number(res.getBody().confirmed_balance)).to.equal(255000);
    expect(Number(res.getBody().available_balance)).to.equal(255000);
  });
}
EOF

# 02 - CASE 2: ADVANCE REQUEST (OB ajukan + rincian barang + revisi + HRD ACC)
cat << 'EOF' > "$ROOT/02-Case2-AdvanceRequest/folder.bru"
meta {
  name: 02 - Case 2 (Advance Request)
  seq: 3
}
EOF

cat << 'EOF' > "$ROOT/02-Case2-AdvanceRequest/01-ob-create-advance-request.bru"
meta {
  name: 01 - OB Ajukan Dana + Rincian Barang
  type: http
  seq: 1
}

post {
  url: {{base_url}}/api/v1/allocations
  body: json
  auth: bearer
}

auth:bearer {
  token: {{ob_token}}
}

body:json {
  {
    "flow_type": "advance_request",
    "period_type": "daily",
    "requires_hrd_approval": false,
    "purpose": "Pembelian alat kebersihan dan galon kantor",
    "items": [
      {
        "item_name": "Sapu lantai ijuk",
        "quantity": 2,
        "estimated_amount": "50000.00",
        "usage_purpose": "Membersihkan ruang kerja lantai 1 & 2",
        "is_replacement": true,
        "damage_reason": "Gagang sapu lama patah saat dipakai"
      },
      {
        "item_name": "Isi ulang galon Aqua",
        "quantity": 3,
        "estimated_amount": "66000.00",
        "usage_purpose": "Air minum karyawan kantor",
        "is_replacement": false
      }
    ]
  }
}

script:post-response {
  const data = res.getBody();
  if (res.getStatus() === 201 && data && data.id) {
    bru.setEnvVar("c2_allocation_id", data.id);
  }
}

tests {
  test("advance_request created with auto sum 116000", function() {
    expect(res.getStatus()).to.equal(201);
    expect(res.getBody().status).to.equal("pending");
    expect(Number(res.getBody().requested_amount)).to.equal(116000);
    expect(res.getBody().items.length).to.equal(2);
  });
}
EOF

cat << 'EOF' > "$ROOT/02-Case2-AdvanceRequest/02-ob-upload-damage-photo.bru"
meta {
  name: 02 - OB Upload Foto Barang Rusak (damage_photo)
  type: http
  seq: 2
}

post {
  url: {{base_url}}/api/v1/receipts/allocations/{{c2_allocation_id}}?kind=damage_photo
  body: multipartForm
  auth: bearer
}

params:query {
  kind: damage_photo
}

auth:bearer {
  token: {{ob_token}}
}

body:multipart-form {
  file: @file(assets/damage-photo.png)
}

tests {
  test("damage_photo uploaded 201", function() {
    expect(res.getStatus()).to.equal(201);
    expect(res.getBody().kind).to.equal("damage_photo");
  });
}
EOF

cat << 'EOF' > "$ROOT/02-Case2-AdvanceRequest/03-finance-request-revision.bru"
meta {
  name: 03 - Finance Minta Revisi (needs_revision)
  type: http
  seq: 3
}

post {
  url: {{base_url}}/api/v1/allocations/{{c2_allocation_id}}/decision
  body: json
  auth: bearer
}

auth:bearer {
  token: {{finance_token}}
}

body:json {
  {
    "decision": "needs_revision",
    "note": "Tolong tambahkan merk sapu yang biasa dipakai biar awet"
  }
}

tests {
  test("status changed to needs_revision", function() {
    expect(res.getStatus()).to.equal(200);
    expect(res.getBody().allocation.status).to.equal("needs_revision");
  });
}
EOF

cat << 'EOF' > "$ROOT/02-Case2-AdvanceRequest/04-ob-revise-allocation.bru"
meta {
  name: 04 - OB Lengkapi Revisi (Balik Pending)
  type: http
  seq: 4
}

patch {
  url: {{base_url}}/api/v1/allocations/{{c2_allocation_id}}
  body: json
  auth: bearer
}

auth:bearer {
  token: {{ob_token}}
}

body:json {
  {
    "purpose": "Pembelian alat kebersihan (sapu merk Nagata) dan galon kantor"
  }
}

tests {
  test("revised and returned to pending", function() {
    expect(res.getStatus()).to.equal(200);
    expect(res.getBody().status).to.equal("pending");
  });
}
EOF

cat << 'EOF' > "$ROOT/02-Case2-AdvanceRequest/05-finance-escalate-hrd.bru"
meta {
  name: 05 - Finance Eskalasi ke HRD (Wajib ACC HRD)
  type: http
  seq: 5
}

post {
  url: {{base_url}}/api/v1/allocations/{{c2_allocation_id}}/escalate-hrd
  body: json
  auth: bearer
}

auth:bearer {
  token: {{finance_token}}
}

body:json {
  {
    "note": "Perlu ACC Pak Edward karena ganti inventaris kebersihan"
  }
}

tests {
  test("requires_hrd_approval is true", function() {
    expect(res.getStatus()).to.equal(200);
    expect(res.getBody().requires_hrd_approval).to.equal(true);
  });
}
EOF

cat << 'EOF' > "$ROOT/02-Case2-AdvanceRequest/06-guard-finance-approve-blocked-403.bru"
meta {
  name: 06 - [Guard] Finance Bypass ACC HRD (403)
  type: http
  seq: 6
}

post {
  url: {{base_url}}/api/v1/allocations/{{c2_allocation_id}}/decision
  body: json
  auth: bearer
}

auth:bearer {
  token: {{finance_token}}
}

body:json {
  {
    "decision": "approved",
    "note": "Harusnya ditolak 403 karena wajib ACC HRD"
  }
}

tests {
  test("finance blocked 403 when requires_hrd_approval is true", function() {
    expect(res.getStatus()).to.equal(403);
  });
}
EOF

cat << 'EOF' > "$ROOT/02-Case2-AdvanceRequest/07-hrd-approve.bru"
meta {
  name: 07 - HRD Approve (Tahap 1 - Belum Cair)
  type: http
  seq: 7
}

post {
  url: {{base_url}}/api/v1/allocations/{{c2_allocation_id}}/decision
  body: json
  auth: bearer
}

auth:bearer {
  token: {{hrd_token}}
}

body:json {
  {
    "decision": "approved",
    "note": "Disetujui HRD, silakan Finance proses pencairan"
  }
}

tests {
  test("approved by HRD, still not disbursed", function() {
    expect(res.getStatus()).to.equal(200);
    expect(res.getBody().allocation.status).to.equal("approved");
    expect(Number(res.getBody().allocation.approved_amount)).to.equal(116000);
  });
}
EOF

cat << 'EOF' > "$ROOT/02-Case2-AdvanceRequest/08-finance-upload-transfer-proof.bru"
meta {
  name: 08 - Finance Upload Bukti TF (transfer_proof)
  type: http
  seq: 8
}

post {
  url: {{base_url}}/api/v1/receipts/allocations/{{c2_allocation_id}}?kind=transfer_proof
  body: multipartForm
  auth: bearer
}

params:query {
  kind: transfer_proof
}

auth:bearer {
  token: {{finance_token}}
}

body:multipart-form {
  file: @file(assets/transfer-proof.png)
}

tests {
  test("transfer_proof uploaded 201", function() {
    expect(res.getStatus()).to.equal(201);
  });
}
EOF

cat << 'EOF' > "$ROOT/02-Case2-AdvanceRequest/09-finance-disburse.bru"
meta {
  name: 09 - Finance Disburse ke Custodian (Tahap 2)
  type: http
  seq: 9
}

post {
  url: {{base_url}}/api/v1/allocations/{{c2_allocation_id}}/disburse
  body: json
  auth: bearer
}

auth:bearer {
  token: {{finance_token}}
}

body:json {
  {
    "custodian_id": "{{custodian_user_id}}",
    "note": "Transfer Rp116.000 ke Pak Paino"
  }
}

tests {
  test("disbursed 200", function() {
    expect(res.getStatus()).to.equal(200);
    expect(res.getBody().status).to.equal("disbursed");
  });
}
EOF

cat << 'EOF' > "$ROOT/02-Case2-AdvanceRequest/10-custodian-handover-cash.bru"
meta {
  name: 10 - Custodian Serahkan Cash ke OB
  type: http
  seq: 10
}

post {
  url: {{base_url}}/api/v1/allocations/{{c2_allocation_id}}/handover
  body: json
  auth: bearer
}

auth:bearer {
  token: {{custodian_token}}
}

body:json {
  {
    "note": "Cash Rp116.000 sudah diserahkan ke Sopian Hadi"
  }
}

tests {
  test("handover confirmed 200", function() {
    expect(res.getStatus()).to.equal(200);
    expect(res.getBody().cash_handed_over_at).to.not.be.null;
  });
}
EOF

cat << 'EOF' > "$ROOT/02-Case2-AdvanceRequest/11-hrd-acknowledge.bru"
meta {
  name: 11 - HRD Tandai Diketahui (acknowledge)
  type: http
  seq: 11
}

post {
  url: {{base_url}}/api/v1/allocations/{{c2_allocation_id}}/acknowledge
  body: json
  auth: bearer
}

auth:bearer {
  token: {{hrd_token}}
}

body:json {
  {
    "note": "Dana cair dan serah terima sudah diketahui HRD"
  }
}

tests {
  test("acknowledged by HRD 200", function() {
    expect(res.getStatus()).to.equal(200);
    expect(res.getBody().hrd_acknowledged_at).to.not.be.null;
  });
}
EOF

cat << 'EOF' > "$ROOT/02-Case2-AdvanceRequest/12-ob-create-expense.bru"
meta {
  name: 12 - OB Catat Pengeluaran Belanja
  type: http
  seq: 12
}

post {
  url: {{base_url}}/api/v1/transactions
  body: json
  auth: bearer
}

auth:bearer {
  token: {{ob_token}}
}

body:json {
  {
    "allocation_id": "{{c2_allocation_id}}",
    "client_tx_id": "{{c2_client_tx_id}}",
    "tx_type": "out",
    "category": "kebersihan",
    "amount": "116000.00",
    "description": "Beli 2 sapu Nagata + 3 isi ulang galon Aqua"
  }
}

script:pre-request {
  function uuidv4() {
    return "xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx".replace(/[xy]/g, (c) => {
      const r = (Math.random() * 16) | 0;
      const v = c === "x" ? r : (r & 0x3) | 0x8;
      return v.toString(16);
    });
  }
  bru.setEnvVar("c2_client_tx_id", uuidv4());
}

script:post-response {
  const data = res.getBody();
  if ((res.getStatus() === 200 || res.getStatus() === 201) && data && data.id) {
    bru.setEnvVar("c2_tx_id", data.id);
  }
}

tests {
  test("transaction created 201", function() {
    expect(res.getStatus()).to.equal(201);
  });
}
EOF

cat << 'EOF' > "$ROOT/02-Case2-AdvanceRequest/13-ob-upload-purchase-receipt.bru"
meta {
  name: 13 - OB Upload Nota Pembelian
  type: http
  seq: 13
}

post {
  url: {{base_url}}/api/v1/receipts/transactions/{{c2_tx_id}}
  body: multipartForm
  auth: bearer
}

auth:bearer {
  token: {{ob_token}}
}

body:multipart-form {
  file: @file(assets/receipt-1.png)
}

script:post-response {
  const data = res.getBody();
  if (res.getStatus() === 201 && data && data.id) {
    bru.setEnvVar("c2_receipt_id", data.id);
  }
}

tests {
  test("purchase receipt uploaded 201", function() {
    expect(res.getStatus()).to.equal(201);
  });
}
EOF

cat << 'EOF' > "$ROOT/02-Case2-AdvanceRequest/14-finance-verify-expense.bru"
meta {
  name: 14 - Finance Verifikasi Pengeluaran
  type: http
  seq: 14
}

post {
  url: {{base_url}}/api/v1/transactions/{{c2_tx_id}}/verify
  body: json
  auth: bearer
}

auth:bearer {
  token: {{finance_token}}
}

body:json {
  {
    "decision": "approved",
    "note": "Nota sapu & galon sesuai"
  }
}

tests {
  test("transaction verified 200", function() {
    expect(res.getStatus()).to.equal(200);
    expect(res.getBody().status).to.equal("approved");
  });
}
EOF

cat << 'EOF' > "$ROOT/02-Case2-AdvanceRequest/15-detail-case2.bru"
meta {
  name: 15 - Cek Detail Lengkap Case 2
  type: http
  seq: 15
}

get {
  url: {{base_url}}/api/v1/allocations/{{c2_allocation_id}}
  body: none
  auth: bearer
}

auth:bearer {
  token: {{hrd_token}}
}

tests {
  test("detail includes items, approvals, and attachments", function() {
    expect(res.getStatus()).to.equal(200);
    expect(res.getBody().items.length).to.equal(2);
    expect(res.getBody().approvals.length).to.equal(2);
    expect(res.getBody().attachments.length).to.equal(2);
  });
}
EOF

# 03 - CASE 3: REIMBURSEMENT (Talangin dulu -> Multi-Nota -> Auto-Total -> Ganti)
cat << 'EOF' > "$ROOT/03-Case3-Reimbursement/folder.bru"
meta {
  name: 03 - Case 3 (Reimbursement)
  seq: 4
}
EOF

cat << 'EOF' > "$ROOT/03-Case3-Reimbursement/01-custodian-create-reimbursement.bru"
meta {
  name: 01 - Custodian Buat Klaim Reimbursement
  type: http
  seq: 1
}

post {
  url: {{base_url}}/api/v1/allocations
  body: json
  auth: bearer
}

auth:bearer {
  token: {{custodian_token}}
}

body:json {
  {
    "flow_type": "reimbursement",
    "period_type": "daily",
    "assigned_to": "{{ob_user_id}}",
    "requires_hrd_approval": false,
    "purpose": "Talangan darurat kran toilet bocor & galon habis saat Finance meeting"
  }
}

script:post-response {
  const data = res.getBody();
  if (res.getStatus() === 201 && data && data.id) {
    bru.setEnvVar("c3_allocation_id", data.id);
  }
}

tests {
  test("reimbursement created with requested_amount 0", function() {
    expect(res.getStatus()).to.equal(201);
    expect(res.getBody().flow_type).to.equal("reimbursement");
    expect(Number(res.getBody().requested_amount)).to.equal(0);
  });
}
EOF

cat << 'EOF' > "$ROOT/03-Case3-Reimbursement/02-ob-add-expense-1-galon.bru"
meta {
  name: 02 - OB Input Nota 1 (Galon Rp44.000)
  type: http
  seq: 2
}

post {
  url: {{base_url}}/api/v1/transactions
  body: json
  auth: bearer
}

auth:bearer {
  token: {{ob_token}}
}

body:json {
  {
    "allocation_id": "{{c3_allocation_id}}",
    "client_tx_id": "{{c3_client_tx1_id}}",
    "tx_type": "out",
    "category": "galon",
    "amount": "44000.00",
    "description": "Beli 2 galon Aqua darurat"
  }
}

script:pre-request {
  function uuidv4() {
    return "xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx".replace(/[xy]/g, (c) => {
      const r = (Math.random() * 16) | 0;
      const v = c === "x" ? r : (r & 0x3) | 0x8;
      return v.toString(16);
    });
  }
  bru.setEnvVar("c3_client_tx1_id", uuidv4());
}

script:post-response {
  const data = res.getBody();
  if ((res.getStatus() === 200 || res.getStatus() === 201) && data && data.id) {
    bru.setEnvVar("c3_tx1_id", data.id);
  }
}

tests {
  test("expense 1 created 201", function() {
    expect(res.getStatus()).to.equal(201);
  });
}
EOF

cat << 'EOF' > "$ROOT/03-Case3-Reimbursement/03-ob-upload-receipt-1.bru"
meta {
  name: 03 - OB Upload Foto Nota 1
  type: http
  seq: 3
}

post {
  url: {{base_url}}/api/v1/receipts/transactions/{{c3_tx1_id}}
  body: multipartForm
  auth: bearer
}

auth:bearer {
  token: {{ob_token}}
}

body:multipart-form {
  file: @file(assets/receipt-1.png)
}

tests {
  test("receipt 1 uploaded 201", function() {
    expect(res.getStatus()).to.equal(201);
  });
}
EOF

cat << 'EOF' > "$ROOT/03-Case3-Reimbursement/04-ob-add-expense-2-bangunan.bru"
meta {
  name: 04 - OB Input Nota 2 (Toko Bangunan Rp85.000)
  type: http
  seq: 4
}

post {
  url: {{base_url}}/api/v1/transactions
  body: json
  auth: bearer
}

auth:bearer {
  token: {{ob_token}}
}

body:json {
  {
    "allocation_id": "{{c3_allocation_id}}",
    "client_tx_id": "{{c3_client_tx2_id}}",
    "tx_type": "out",
    "category": "toko bangunan",
    "amount": "85000.00",
    "description": "Beli kran kuningan + seal tape karena kran toilet patah"
  }
}

script:pre-request {
  function uuidv4() {
    return "xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx".replace(/[xy]/g, (c) => {
      const r = (Math.random() * 16) | 0;
      const v = c === "x" ? r : (r & 0x3) | 0x8;
      return v.toString(16);
    });
  }
  bru.setEnvVar("c3_client_tx2_id", uuidv4());
}

script:post-response {
  const data = res.getBody();
  if ((res.getStatus() === 200 || res.getStatus() === 201) && data && data.id) {
    bru.setEnvVar("c3_tx2_id", data.id);
  }
}

tests {
  test("expense 2 created 201", function() {
    expect(res.getStatus()).to.equal(201);
  });
}
EOF

cat << 'EOF' > "$ROOT/03-Case3-Reimbursement/05-guard-approve-missing-receipt-409.bru"
meta {
  name: 05 - [Guard] Approve Sebelum Nota 2 Diupload (409)
  type: http
  seq: 5
}

post {
  url: {{base_url}}/api/v1/allocations/{{c3_allocation_id}}/decision
  body: json
  auth: bearer
}

auth:bearer {
  token: {{finance_token}}
}

body:json {
  {
    "decision": "approved",
    "note": "Harusnya ditolak 409 karena transaksi 2 belum ada nota"
  }
}

tests {
  test("blocked 409 when any reimbursement tx lacks receipt", function() {
    expect(res.getStatus()).to.equal(409);
  });
}
EOF

cat << 'EOF' > "$ROOT/03-Case3-Reimbursement/06-ob-upload-receipt-2.bru"
meta {
  name: 06 - OB Upload Foto Nota 2
  type: http
  seq: 6
}

post {
  url: {{base_url}}/api/v1/receipts/transactions/{{c3_tx2_id}}
  body: multipartForm
  auth: bearer
}

auth:bearer {
  token: {{ob_token}}
}

body:multipart-form {
  file: @file(assets/receipt-2.png)
}

script:post-response {
  const data = res.getBody();
  if (res.getStatus() === 201 && data && data.id) {
    bru.setEnvVar("c3_receipt_id", data.id);
  }
}

tests {
  test("receipt 2 uploaded 201", function() {
    expect(res.getStatus()).to.equal(201);
  });
}
EOF

cat << 'EOF' > "$ROOT/03-Case3-Reimbursement/07-finance-check-auto-total.bru"
meta {
  name: 07 - Finance Cek Totalan Otomatis (Rp129.000)
  type: http
  seq: 7
}

get {
  url: {{base_url}}/api/v1/allocations/{{c3_allocation_id}}
  body: none
  auth: bearer
}

auth:bearer {
  token: {{finance_token}}
}

tests {
  test("requested_amount auto-totaled to 129000", function() {
    expect(res.getStatus()).to.equal(200);
    expect(Number(res.getBody().requested_amount)).to.equal(129000);
  });
}
EOF

cat << 'EOF' > "$ROOT/03-Case3-Reimbursement/08-finance-approve-reimbursement.bru"
meta {
  name: 08 - Finance Approve Totalan Nota
  type: http
  seq: 8
}

post {
  url: {{base_url}}/api/v1/allocations/{{c3_allocation_id}}/decision
  body: json
  auth: bearer
}

auth:bearer {
  token: {{finance_token}}
}

body:json {
  {
    "decision": "approved",
    "note": "Total 2 nota Rp129.000 valid, siap diganti"
  }
}

tests {
  test("approved for 129000", function() {
    expect(res.getStatus()).to.equal(200);
    expect(res.getBody().allocation.status).to.equal("approved");
    expect(Number(res.getBody().allocation.approved_amount)).to.equal(129000);
  });
}
EOF

cat << 'EOF' > "$ROOT/03-Case3-Reimbursement/09-finance-upload-transfer-proof.bru"
meta {
  name: 09 - Finance Upload Bukti TF Penggantian
  type: http
  seq: 9
}

post {
  url: {{base_url}}/api/v1/receipts/allocations/{{c3_allocation_id}}?kind=transfer_proof
  body: multipartForm
  auth: bearer
}

params:query {
  kind: transfer_proof
}

auth:bearer {
  token: {{finance_token}}
}

body:multipart-form {
  file: @file(assets/transfer-proof.png)
}

tests {
  test("transfer_proof uploaded 201", function() {
    expect(res.getStatus()).to.equal(201);
  });
}
EOF

cat << 'EOF' > "$ROOT/03-Case3-Reimbursement/10-finance-disburse-reimbursement.bru"
meta {
  name: 10 - Finance Disburse Penggantian ke Custodian
  type: http
  seq: 10
}

post {
  url: {{base_url}}/api/v1/allocations/{{c3_allocation_id}}/disburse
  body: json
  auth: bearer
}

auth:bearer {
  token: {{finance_token}}
}

body:json {
  {
    "note": "Penggantian talangan Rp129.000 sudah ditransfer ke Pak Paino"
  }
}

tests {
  test("reimbursement disbursed 200", function() {
    expect(res.getStatus()).to.equal(200);
    expect(res.getBody().status).to.equal("disbursed");
  });
}
EOF

cat << 'EOF' > "$ROOT/03-Case3-Reimbursement/11-finance-verify-tx1.bru"
meta {
  name: 11 - Finance Verifikasi Nota 1 (Galon)
  type: http
  seq: 11
}

post {
  url: {{base_url}}/api/v1/transactions/{{c3_tx1_id}}/verify
  body: json
  auth: bearer
}

auth:bearer {
  token: {{finance_token}}
}

body:json {
  {
    "decision": "approved",
    "note": "Nota galon valid"
  }
}

tests {
  test("tx1 verified 200", function() {
    expect(res.getStatus()).to.equal(200);
    expect(res.getBody().status).to.equal("approved");
  });
}
EOF

cat << 'EOF' > "$ROOT/03-Case3-Reimbursement/12-finance-verify-tx2.bru"
meta {
  name: 12 - Finance Verifikasi Nota 2 (Toko Bangunan)
  type: http
  seq: 12
}

post {
  url: {{base_url}}/api/v1/transactions/{{c3_tx2_id}}/verify
  body: json
  auth: bearer
}

auth:bearer {
  token: {{finance_token}}
}

body:json {
  {
    "decision": "approved",
    "note": "Nota kran & seal tape valid"
  }
}

tests {
  test("tx2 verified 200", function() {
    expect(res.getStatus()).to.equal(200);
    expect(res.getBody().status).to.equal("approved");
  });
}
EOF

cat << 'EOF' > "$ROOT/03-Case3-Reimbursement/13-summary-case3.bru"
meta {
  name: 13 - Cek Saldo Akhir Case 3 (Lunas = 0)
  type: http
  seq: 13
}

get {
  url: {{base_url}}/api/v1/transactions/allocations/{{c3_allocation_id}}/summary
  body: none
  auth: bearer
}

auth:bearer {
  token: {{finance_token}}
}

tests {
  test("reimbursement balanced to 0", function() {
    expect(res.getStatus()).to.equal(200);
    expect(Number(res.getBody().disbursed_amount)).to.equal(129000);
    expect(Number(res.getBody().approved_out)).to.equal(129000);
    expect(Number(res.getBody().confirmed_balance)).to.equal(0);
    expect(Number(res.getBody().available_balance)).to.equal(0);
  });
}
EOF

# 04 - RECEIPTS SIGNED URL (HMAC-SHA256)
cat << 'EOF' > "$ROOT/04-Receipts-SignedURL/folder.bru"
meta {
  name: 04 - Receipts Signed URL
  seq: 5
}
EOF

cat << 'EOF' > "$ROOT/04-Receipts-SignedURL/01-generate-signed-url.bru"
meta {
  name: 01 - Generate Signed URL (Dari Nota Case 1)
  type: http
  seq: 1
}

post {
  url: {{base_url}}/api/v1/receipts/{{c1_receipt_id}}/signed-url
  body: none
  auth: bearer
}

auth:bearer {
  token: {{finance_token}}
}

script:post-response {
  const data = res.getBody();
  if (res.getStatus() === 200 && data && data.url) {
    bru.setEnvVar("signed_url", data.url);
  }
}

tests {
  test("signed url generated 200", function() {
    expect(res.getStatus()).to.equal(200);
    expect(res.getBody().url).to.include("/api/v1/receipts/signed/");
  });
}
EOF

cat << 'EOF' > "$ROOT/04-Receipts-SignedURL/02-open-signed-url-valid.bru"
meta {
  name: 02 - Buka File Via Signed URL (Tanpa Token -> 200)
  type: http
  seq: 2
}

get {
  url: {{base_url}}{{signed_url}}
  body: none
  auth: none
}

tests {
  test("file served 200 with nosniff", function() {
    expect(res.getStatus()).to.equal(200);
    expect(res.getHeader("x-content-type-options")).to.equal("nosniff");
  });
}
EOF

cat << 'EOF' > "$ROOT/04-Receipts-SignedURL/03-open-signed-url-tampered-401.bru"
meta {
  name: 03 - [Guard] Tamper Signature -> 401
  type: http
  seq: 3
}

get {
  url: {{base_url}}{{signed_url}}0
  body: none
  auth: none
}

tests {
  test("tampered signature rejected 401", function() {
    expect(res.getStatus()).to.equal(401);
  });
}
EOF

echo "Done! Bruno collection generated at ./$ROOT"