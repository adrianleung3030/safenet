# SafeNet

A student online safety platform covering OS-level network interception through to cloud infrastructure.

Written as a practical reference for senior full-stack Rust engineers building
this kind of product.

```
safenet/
├── shared-types/    Rust library: domain types shared across all services
├── agent/           Rust binary: on-device network filter (Windows · macOS · Linux)
├── classifier/      Python: FastAPI AI classification and event API
├── dashboard/       React: admin dashboard (alerts · policies · reports)
└── infra/           Terraform: AWS production infrastructure
```

---

## Architecture

```
┌──────────────────────────────────────────────────────────────────────────────┐
│  Student Device  (Windows / macOS / Linux)                                   │
│                                                                               │
│  ┌────────────────────────────────────────────────────────────────────────┐  │
│  │  SafeNet Agent  (Rust)                                                 │  │
│  │                                                                         │  │
│  │  OS Network Hook                                                        │  │
│  │  ├── Windows: Windows Filtering Platform (WFP)                         │  │
│  │  ├── macOS:   Network Extension (NEFilterDataProvider)                 │  │
│  │  └── Linux:   NFQueue / dev-mode TCP listener                          │  │
│  │         │                                                               │  │
│  │         ▼                                                               │  │
│  │  TLS SNI extraction  ──►  Rule cache (DashMap) ──►  Decision           │  │
│  │                                │                                        │  │
│  │                    allow / block / inspect / flag                       │  │
│  │                                │                                        │  │
│  │                     (inspect path only)                                 │  │
│  │                                ▼                                        │  │
│  │  TLS MITM (rustls + rcgen)                                              │  │
│  │  ├── Terminate client TLS (forged cert signed by local CA)             │  │
│  │  ├── Forward decrypted content to classifier API                       │  │
│  │  └── Re-establish TLS to upstream server                               │  │
│  │                                │                                        │  │
│  │                                ▼                                        │  │
│  │  Activity Reporter  ──► batch ──► POST /api/v1/events                  │  │
│  └────────────────────────────────────────────────────────────────────────┘  │
└────────────────────────────┬──────────────────────────────────────────────────┘
                             │ HTTPS
┌────────────────────────────▼──────────────────────────────────────────────────┐
│  AWS Cloud  (ap-southeast-2)                                                  │
│                                                                               │
│  ┌─────────────────────┐        ┌─────────────────────────────────────────┐  │
│  │  Classifier API     │        │  SQS                                    │  │
│  │  (Python / ECS)     │        │  ├── events-queue  (activity log)       │  │
│  │                     │──────► │  └── alerts-queue  (high-risk alerts)   │  │
│  │  POST /classify     │        └───────────────────────────┬─────────────┘  │
│  │  POST /events       │                                    │                 │
│  │  GET  /policies     │                                    ▼                 │
│  │  GET  /alerts       │                           Lambda alert-processor     │
│  │  GET  /events/stream│                           └──► SNS ──► staff email  │
│  └──────────┬──────────┘                                                      │
│             │                                                                  │
│             ▼                                                                  │
│       PostgreSQL (RDS)                                                         │
│       ├── filter_rules                                                         │
│       ├── activity_logs                                                        │
│       └── alerts                                                               │
└────────────────────────────────────────────────────────────────────────────────┘
                             │
               ┌─────────────▼──────────────┐
               │  React Dashboard (S3 + CF) │
               │  Monitor · Policies · Reports│
               └─────────────────────────────┘
```

---

## Engineering concepts demonstrated

| Concept | Location | Detail |
|---|---|---|
| TLS SNI extraction | `agent/src/filter/sni.rs` | Parse ClientHello bytes without consuming the stream |
| Async TCP tunnel | `agent/src/filter/proxy.rs` | Bidirectional zero-copy relay with `tokio::io::copy` |
| TLS MITM | `agent/src/tls/mod.rs` | rcgen cert generation + rustls acceptor/connector |
| DashMap rule cache | `agent/src/cache.rs` | Lock-free reads, atomic sync, epoch versioning |
| Windows WFP | `agent/src/platform/windows.rs` | WFP engine registration, callout architecture |
| macOS Network Extension | `agent/src/platform/macos.rs` | NEFilterDataProvider IPC pattern |
| Linux NFQueue | `agent/src/platform/linux.rs` | Netfilter packet interception, verdict flow |
| Cross-platform #[cfg] | `agent/src/platform/mod.rs` | Compile-time OS dispatch |
| Activity batching | `agent/src/reporter.rs` | Mutex-guarded buffer, periodic flush, fail-open |
| FastAPI async | `classifier/app/routers/` | Async SQLAlchemy, Pydantic v2, dependency injection |
| ML classification | `classifier/app/ml/classifier.py` | Keyword engine (swap for transformer model) |
| SSE real-time stream | `classifier/app/routers/events.py` | asyncio.Queue + StreamingResponse |
| Typed API client | `dashboard/src/api/client.ts` | Full TypeScript types, SSE subscription |
| useReducer state | `dashboard/src/components/PolicyEditor.tsx` | Local reducer for CRUD table |
| Terraform VPC | `infra/modules/vpc/main.tf` | Public/private subnets, NAT, flow logs |
| ECS Fargate | `infra/modules/ecs/main.tf` | ALB, auto-scaling, circuit breaker |
| SQS pipeline | `infra/modules/sqs/main.tf` | Dead-letter queues, long polling |
| Lambda + SNS | `infra/modules/lambda/main.tf` | SQS trigger, alert notification pipeline |

---

## Running locally

### Prerequisites

| Tool | Version |
|---|---|
| Rust + Cargo | 1.75+ |
| Python | 3.12+ |
| Node.js | 20+ |
| Docker + Compose | Any recent |

### Option A: Docker Compose (recommended)

```bash
docker-compose up
```

Open http://localhost:5173 for the React dashboard.
Open http://localhost:8001/docs for the classifier OpenAPI docs.

### Option B: Run each service manually

**1. Rust agent (dev-mode, no OS privileges)**

```bash
cd /path/to/safenet   # workspace root (Cargo.toml is here)
SAFENET_STUDENT_ID=stu-001 cargo run -p safenet-agent --features dev-mode
# Control server: http://localhost:9090
# Dev listener:   http://localhost:8080
```

**2. Python classifier API**

```bash
cd classifier
pip install fastapi uvicorn sqlalchemy pydantic httpx aiosqlite
uvicorn app.main:app --reload --port 8001
# API: http://localhost:8001
# Docs: http://localhost:8001/docs
```

**3. React dashboard**

```bash
cd dashboard
npm install
npm run dev
# http://localhost:5173
```

---

## Running the tests

### Rust (19 tests)

```bash
# From workspace root
cargo test
```

```
test cache::tests::empty_cache_returns_none    ... ok
test cache::tests::exact_domain_blocked        ... ok
test cache::tests::www_prefix_matches_bare_rule ... ok
test cache::tests::subdomain_matches_parent_domain ... ok
test cache::tests::disabled_rule_not_matched   ... ok
test cache::tests::sync_replaces_all_rules     ... ok
test cache::tests::epoch_increments_each_sync  ... ok
test cache::tests::inspect_action_returned_correctly ... ok
test cache::tests::flag_action_returned_correctly    ... ok
test filter::sni::tests::extracts_simple_hostname    ... ok
test filter::sni::tests::extracts_www_hostname       ... ok
test filter::sni::tests::extracts_long_hostname      ... ok
test filter::sni::tests::rejects_non_tls             ... ok
test filter::sni::tests::rejects_short_data          ... ok
test filter::sni::tests::rejects_non_handshake_record ... ok
test filter::proxy::tests::tunnel_relays_payload     ... ok
test tls::tests::generate_ca_ok                      ... ok
test tls::tests::leaf_cert_for_hostname              ... ok
test tls::tests::leaf_cert_for_subdomain             ... ok

test result: ok. 19 passed; 0 failed
```

### Python (15 tests)

```bash
cd classifier
python -m pytest tests/ -v
```

### React (8 tests)

```bash
cd dashboard
npm test
```

---

## Key Rust patterns used

### DashMap: lock-free rule cache

```rust
// Reads are lock-free (shard-level read guard, never blocks writers).
// Write (sync) atomically clears and replaces all rules.
pub fn evaluate(&self, hostname: &str) -> Option<(RuleAction, String)> {
    let bare = strip_www(hostname);
    for entry in self.rules.iter() {          // shard-level read guard
        let rule = entry.value();
        if !rule.enabled { continue; }
        for domain in &rule.domains {
            if bare == strip_www(domain) || bare.ends_with(&format!(".{}", strip_www(domain))) {
                return Some((rule.action.clone(), rule.name.clone()));
            }
        }
    }
    None
}
```

### TLS SNI extraction: peek without consuming

```rust
// peek() reads bytes from the TCP buffer WITHOUT consuming them.
// The TLS handshake proceeds normally after we extract the hostname.
pub async fn peek_sni(stream: &TcpStream) -> Option<String> {
    let mut buf = vec![0u8; 1024];
    let n = stream.peek(&mut buf).await.ok()?;
    parse_sni(&buf[..n])
}
```

### rcgen 0.14: signed leaf certificates

```rust
// Build an Issuer from the CA params + signing key.
// Sign a leaf cert for the target hostname.
fn make_leaf_cert(hostname: &str, ca: &LocalCa) -> Result<(CertificateDer, PrivateKeyDer)> {
    let leaf_key = KeyPair::generate()?;
    let mut params = CertificateParams::new(vec![hostname.to_string()])?;
    let issuer    = Issuer::from_params(&ca.params, &ca.key);  // rcgen 0.14 API
    let cert      = params.signed_by(&leaf_key, &issuer)?;
    // ...
}
```

### Fail-open error handling

```rust
// If TLS inspection fails for any reason, allow the connection.
// A broken security feature must never break student connectivity.
RuleAction::Inspect if is_tls => {
    match self.tls.intercept(client, &hostname, dest).await {
        Ok(r)  => (true, r.category, r.confidence),
        Err(e) => {
            tracing::warn!(error = %e, "inspection failed, failing open");
            proxy::tunnel(client, dest).await?;
            (false, None, None)
        }
    }
}
```

### MutexGuard dropped before await

```rust
// WRONG: holds MutexGuard across an await point (future is not Send)
// let buf = self.buffer.lock().unwrap();
// let len = buf.len();
// self.flush().await;  // ❌ MutexGuard still alive

// CORRECT: drop guard before awaiting
pub async fn record(&self, event: ActivityEvent) {
    let len = {
        let mut buf = self.buffer.lock().unwrap();
        buf.push(event);
        buf.len()
    };  // ← guard dropped here
    if len >= self.config.batch_size {
        self.flush().await;  // ✅ no guard held
    }
}
```

---

## Production deployment

```bash
# Build and push the classifier image
docker build -t safenet-classifier ./classifier
docker tag  safenet-classifier 123456789012.dkr.ecr.ap-southeast-2.amazonaws.com/safenet-classifier:latest
docker push 123456789012.dkr.ecr.ap-southeast-2.amazonaws.com/safenet-classifier:latest

# Build and upload the React dashboard
cd dashboard && npm run build
aws s3 sync dist/ s3://safenet-dashboard-prod/ --delete

# Deploy infrastructure
cd infra/environments/prod
cp terraform.tfvars.example terraform.tfvars   # fill in values
terraform init
terraform apply
```

---

## Extending the project

**Real ML models**: replace `classifier/app/ml/classifier.py`'s keyword engine with:
```python
from transformers import pipeline
classifier = pipeline("text-classification", model="your-fine-tuned-model")
result = classifier(content)
```

**Real OS network hook**: on Linux, set `default-features = []` in agent Cargo.toml and add the NFQueue iptables rules. On Windows, ship the WFP `.sys` driver alongside the agent binary.

**Authentication**: add JWT middleware to the FastAPI routes and Bearer token auth to the agent's cloud API calls.

**Multi-tenancy**: add `school_id` to all models and scope every query accordingly.

**PostgreSQL in dev**: change `DATABASE_URL` to `postgresql+asyncpg://...` and run `docker-compose up postgres`.
