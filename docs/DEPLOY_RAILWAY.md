# Put HSIP live on Railway

About 15 minutes in the Railway website. Nothing to install. The image was built and started in testing on 2026-12-27 (port set by the host, disk owned by root, sign-up and every console page checked).

> **Already live? Never set a new `HSP_MASTER_KEY`.** The first start without it creates `/data/master.key`, and everything is encrypted with that key. A different value stops the server from starting. Back up the existing one instead (below). You may then set `HSP_MASTER_KEY` to that exact value.

## Back up the master key

In PowerShell on the Mac:

```powershell
brew install railway
railway login
if (-not (Test-Path ~/.ssh/id_ed25519)) { ssh-keygen -t ed25519 -f ~/.ssh/id_ed25519 }
railway ssh -p 3daae0bc-844d-4c1e-9e32-8f13fc97c3f3 -e production -s hsip-platform -- cat /data/master.key
```

On Linux (Zorin OS), in the Terminal, the same except the install line and the key check:

```bash
bash <(curl -fsSL https://railway.com/install.sh)     # then close and reopen the Terminal
railway login
[ -f ~/.ssh/id_ed25519 ] || ssh-keygen -t ed25519 -f ~/.ssh/id_ed25519
railway ssh -p 3daae0bc-844d-4c1e-9e32-8f13fc97c3f3 -e production -s hsip-platform -- cat /data/master.key
```

`ssh-keygen` asks for a passphrase: press Enter twice for none. The last command asks to register your SSH key the first time: accept. It prints 64 characters. Save them in your password manager, and never paste them in a chat. If it cannot connect, the app may be asleep: open the site once and try again.

## Turn on email (password reset, invitations)

You need a domain you own: mail services only send to your customers from an address on a domain you have verified (the `up.railway.app` address does not count).

1. Create an account at resend.com, add your domain, and add the DNS records it shows at the place you bought the domain. Wait until it says verified.
2. Create an API key.
3. In Railway, **Variables**: `HSP_EMAIL_API_KEY` = the key, `HSP_EMAIL_FROM` = for example `HSIP <no-reply@yourdomain.com>`. Deploy.
4. On "Forgot your password?", a "Get a link by email" option now appears. Try it with your own account.

## Turn on payments (Stripe)

Do everything in Stripe's test mode (a sandbox) first, then repeat with live mode. Keys and price IDs differ between the two.

1. **Product catalog**, add two products with a monthly recurring price in USD: HSIP Team $79, HSIP Business $399. Copy each **price** ID (`price_...`, not `prod_...`).
2. **Customer portal** settings: allow customers to cancel and to switch plans, add both products to the switchable list, save. Without this, moving from Team to Business does not work.
3. **Webhooks**: add an endpoint `https://hsip-platform-production.up.railway.app/v1/stripe/webhook` with the events `checkout.session.completed`, `customer.subscription.updated`, `customer.subscription.deleted`. Copy its signing secret (`whsec_...`).
4. **API keys**: copy the secret key (`sk_test_...`).
5. In Railway, service `hsip-platform`, **Variables**, add `HSP_STRIPE_SECRET_KEY`, `HSP_STRIPE_WEBHOOK_SECRET`, `HSP_STRIPE_PRICE_TEAM`, `HSP_STRIPE_PRICE_BUSINESS`, then deploy.
6. Test with a throwaway HSIP account, not your own (a test customer cannot be reused in live mode): **Billing**, **Upgrade** to Team, card `4242 4242 4242 4242`, any future date and CVC. The plan should change to Team. Then switch to Business and cancel.
7. While test keys are set, anyone can "pay" with that test card. Test, then replace all four values with the live ones the same day, or remove them.

## 1. Make two secret keys (PowerShell 7)

Run this twice. The first result is `HSP_MASTER_KEY`, the second is `HSP_OPERATOR_KEY`.

```powershell
-join ([System.Security.Cryptography.RandomNumberGenerator]::GetBytes(32) | ForEach-Object { $_.ToString('x2') })
```

Save both in your password manager **before** going on. If the master key is lost, every organization's signing key is lost with it, and no proof can be signed again under those keys.

## 2. Create the service

1. railway.com, **New Project**, **Deploy from GitHub repo**, pick `HSIP-1PHASE`, branch `main`. Railway reads `railway.toml` and builds `Dockerfile.platform` by itself.
2. In the service, **Settings**, **Networking**, **Generate Domain**. Copy the address (looks like `something.up.railway.app`).
3. Right-click the service, **Attach Volume**, mount path `/data`. Without it, all accounts and proofs vanish on every redeploy.

## 3. Variables (service, Variables tab)

| Name | Value |
|---|---|
| `HSP_MASTER_KEY` | first key from step 1 |
| `HSP_OPERATOR_KEY` | second key from step 1 (opens the Admin login at `/operator`) |
| `HSP_PUBLIC_URL` | `https://` plus the domain from step 2 |
| `HSP_CLIENT_IP_HEADER` | `x-real-ip` |
| `HSP_OTS` | `1` (free Bitcoin timestamps through OpenTimestamps) |

Do not set `PORT`; Railway sets it. Leave the Stripe and email variables out for now: with them unset, upgrades are applied by you from the Admin login and invitations are copy-paste links.

## 4. Check it

Open `https://<your domain>/health` (should say ok), then the domain itself, sign up, create a stream and an API key, and send one test record from the Quickstart page.

## What this costs and what it does not do

- Railway bills for running time and disk. One small service with a 1 GB volume is the smallest setup; check the Usage page after a few days.
- One machine, SQLite on the volume. Back up the volume (Railway volume backups) and keep the master key outside Railway too.
- `x-real-ip` is the header Railway's public edge sets for the visitor's address. Railway's own forum says this is not a written guarantee, so per-IP limits are best effort.
- Plans and prices come from `crates/hsip-platform/src/plans.rs` (Starter is free: 1,000 proofs a month, 2 streams, 2 seats). The paid prices there (Team $79, Business $399 a month) are confirmed by the owner; payment is off until Stripe is configured.
