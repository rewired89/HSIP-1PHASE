import { useEffect, useState } from 'react'
import { Link, Navigate, useNavigate, useParams } from 'react-router-dom'
import { api } from '../api.js'
import { useAuth } from '../auth.jsx'
import { Logo } from '../icons.jsx'
import { download } from '../format.js'
import { CopyField, Loading } from '../ui.jsx'

function Frame({ title, sub, children, foot }) {
  return (
    <div className="auth">
      <div className="auth-art">
        <div className="row" style={{ gap: 12 }}><Logo size={36} /><strong style={{ fontSize: 18 }}>HSIP</strong></div>
        <h1>Evidence that holds up when someone asks, “how do we know?”</h1>
        <p>Every decision your systems make becomes a signed, hash-chained, independently verifiable record. We store a fingerprint of each record and the labels you choose to send, never the record itself.</p>
        <ul>
          <li>Tamper-evident: a changed record or a broken chain shows up when checked</li>
          <li>Auditors can check records offline with open tools, no account needed</li>
          <li>Exportable evidence packs for regulators and counterparties</li>
        </ul>
      </div>
      <div className="auth-form">
        <div style={{ width: '100%', maxWidth: 380 }}>
          <h1 style={{ marginBottom: 6 }}>{title}</h1>
          <p className="muted" style={{ marginBottom: 18 }}>{sub}</p>
          {children}
          <div className="small muted" style={{ marginTop: 18 }}>{foot}</div>
        </div>
      </div>
    </div>
  )
}

function useSubmit(fn) {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  return {
    busy,
    error,
    run: async (e) => {
      e?.preventDefault()
      setBusy(true)
      setError('')
      try { await fn() } catch (err) { setError(err.message) } finally { setBusy(false) }
    },
  }
}

export function Login() {
  const { status, signIn } = useAuth()
  const nav = useNavigate()
  const [f, setF] = useState({ email: '', password: '' })
  const s = useSubmit(async () => { signIn(await api.post('/v1/auth/login', f, { token: null })); nav('/') })
  if (status === 'in') return <Navigate to="/" replace />
  return (
    <Frame title="Sign in" sub="Welcome back." foot={<>New here? <Link to="/signup">Create a free account</Link><br />Running HSIP? <Link to="/operator">Admin login</Link> · <Link to="/enterprise">See Enterprise options</Link></>}>
      <form className="col" onSubmit={s.run}>
        <label className="f">Email<input type="email" autoComplete="username" required value={f.email} onChange={(e) => setF({ ...f, email: e.target.value })} /></label>
        <label className="f">Password<input type="password" autoComplete="current-password" required value={f.password} onChange={(e) => setF({ ...f, password: e.target.value })} /></label>
        {s.error && <div className="err">{s.error}</div>}
        <button className="btn primary" disabled={s.busy}>{s.busy ? 'Signing in…' : 'Sign in'}</button>
        <Link className="small" to="/forgot-password">Forgot your password?</Link>
      </form>
    </Frame>
  )
}

/** Opens a 24-hour guest workspace: no email, no password. */
export function GuestButton({ className = 'btn', style }) {
  const { signIn } = useAuth()
  const nav = useNavigate()
  const s = useSubmit(async () => { signIn(await api.post('/v1/auth/guest', {}, { token: null })); nav('/') })
  return (
    <>
      <button type="button" className={className} style={style} disabled={s.busy} onClick={s.run}>{s.busy ? 'Opening…' : 'Try it for 24 hours, no email'}</button>
      {s.error && <div className="err">{s.error}</div>}
    </>
  )
}

/** A guest becoming a normal free account, keeping the workspace. */
export function Claim() {
  const { status, user, signIn } = useAuth()
  const nav = useNavigate()
  const [f, setF] = useState({ name: '', org_name: '', email: '', password: '' })
  const [made, setMade] = useState(null)
  const s = useSubmit(async () => { setMade(await api.post('/v1/auth/claim', f)) })
  if (made) return <SaveCode code={made.recovery_code} onDone={() => { nav('/'); signIn(made) }} />
  if (status === 'loading') return <Loading />
  if (status !== 'in') return <Navigate to="/signup" replace />
  if (!user.guest_expires_at) return <Navigate to="/" replace />
  return (
    <Frame title="Keep your workspace" sub="Create a free account. Your streams, records and API keys stay as they are." foot={<Link to="/">Back to the workspace</Link>}>
      <AccountForm f={f} setF={setF} s={s} />
    </Frame>
  )
}

function AccountForm({ f, setF, s }) {
  return (
    <form className="col" onSubmit={s.run}>
      <label className="f">Your name<input required autoComplete="name" value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} /></label>
      <label className="f">Workspace name<input required minLength={2} value={f.org_name} onChange={(e) => setF({ ...f, org_name: e.target.value })} /><span className="hint">Your company, your project, or just your own name.</span></label>
      <label className="f">Email<input type="email" required autoComplete="username" value={f.email} onChange={(e) => setF({ ...f, email: e.target.value })} /><span className="hint">Any email works, personal or work.</span></label>
      <label className="f">Password<input type="password" required minLength={10} autoComplete="new-password" value={f.password} onChange={(e) => setF({ ...f, password: e.target.value })} /><span className="hint">At least 10 characters.</span></label>
      {s.error && <div className="err">{s.error}</div>}
      <button className="btn primary" disabled={s.busy}>{s.busy ? 'Creating…' : 'Create account'}</button>
    </form>
  )
}

/** The code plus ways to keep it. Used after sign-up, recovery and in Settings. */
export function RecoveryCode({ code }) {
  return (
    <div className="col">
      <CopyField label="Your recovery code" value={code} />
      <div><button type="button" className="btn sm" onClick={() => download('hsip-recovery-code.txt', `HSIP recovery code\n${window.location.origin}\n\n${code}\n\nUse it at "Forgot your password?" together with your email. It works once.\n`, 'text/plain')}>Download as a file</button></div>
    </div>
  )
}

function SaveCode({ code, onDone, title = 'Save your recovery code' }) {
  const [ok, setOk] = useState(false)
  return (
    <Frame title={title} sub="If you ever forget your password, this code lets you back in." foot={null}>
      <div className="col">
        <RecoveryCode code={code} />
        <div className="note warn">We show it only once and cannot look it up for you. Lose both the password and this code, and nobody can open your account again, not even us.</div>
        <label className="row"><input type="checkbox" style={{ width: 'auto' }} checked={ok} onChange={(e) => setOk(e.target.checked)} /> I saved it somewhere safe</label>
        <button className="btn primary" disabled={!ok} onClick={onDone}>Continue</button>
      </div>
    </Frame>
  )
}

export function ForgotPassword() {
  const [f, setF] = useState({ email: '', code: '', password: '' })
  const [byEmail, setByEmail] = useState(false)
  const [next, setNext] = useState('')
  const nav = useNavigate()
  useEffect(() => { api.get('/v1/meta', { token: null }).then((m) => setByEmail(!!m.email_enabled)).catch(() => {}) }, [])
  const s = useSubmit(async () => { setNext((await api.post('/v1/auth/recover', f, { token: null })).recovery_code) })
  if (next) return <SaveCode title="Password changed. Here is your new code" code={next} onDone={() => nav('/login')} />
  return (
    <Frame title="Forgot your password?" sub="Use the recovery code you saved when you signed up." foot={<Link to="/login">Back to sign in</Link>}>
      <form className="col" onSubmit={s.run}>
        <label className="f">Email<input type="email" autoComplete="username" required autoFocus value={f.email} onChange={(e) => setF({ ...f, email: e.target.value })} /></label>
        <label className="f">Recovery code<input required autoComplete="off" spellCheck={false} placeholder="XXXXX-XXXXX-XXXXX-XXXXX-XXXXX" value={f.code} onChange={(e) => setF({ ...f, code: e.target.value })} /><span className="hint">Capitals, spaces and dashes do not matter.</span></label>
        <label className="f">New password<input type="password" required minLength={10} autoComplete="new-password" value={f.password} onChange={(e) => setF({ ...f, password: e.target.value })} /><span className="hint">At least 10 characters. Every device is signed out.</span></label>
        {s.error && <div className="err">{s.error}</div>}
        <button className="btn primary" disabled={s.busy}>{s.busy ? 'Checking…' : 'Change password'}</button>
        {byEmail && <Link className="small" to="/forgot-password/email">No code? Get a link by email</Link>}
      </form>
    </Frame>
  )
}

export function ForgotByEmail() {
  const [email, setEmail] = useState('')
  const [sent, setSent] = useState(false)
  const s = useSubmit(async () => { await api.post('/v1/auth/forgot-password', { email }, { token: null }); setSent(true) })
  const back = <Link to="/login">Back to sign in</Link>
  if (sent) {
    return (
      <Frame title="Check your email" sub={`If ${email} has an account, a reset link is on its way. It works once, for one hour.`} foot={back}>
        <div className="note">Nothing after a few minutes? Check your spam folder and that the address is right.</div>
      </Frame>
    )
  }
  return (
    <Frame title="Reset your password" sub="We will email you a link to choose a new one." foot={back}>
      <form className="col" onSubmit={s.run}>
        <label className="f">Email<input type="email" autoComplete="username" required autoFocus value={email} onChange={(e) => setEmail(e.target.value)} /></label>
        {s.error && <div className="err">{s.error}</div>}
        <button className="btn primary" disabled={s.busy}>{s.busy ? 'Sending…' : 'Send reset link'}</button>
      </form>
    </Frame>
  )
}

export function ResetPassword() {
  // The token sits after `#`, so it is never sent to the server in a URL.
  const [token] = useState(() => window.location.hash.slice(1))
  const [f, setF] = useState({ a: '', b: '' })
  const [done, setDone] = useState(false)
  useEffect(() => { window.history.replaceState(null, '', window.location.pathname) }, [])
  const s = useSubmit(async () => {
    if (f.a !== f.b) throw new Error('The two passwords do not match.')
    await api.post('/v1/auth/reset-password', { token, password: f.a }, { token: null })
    setDone(true)
  })
  const again = <Link to="/forgot-password">Ask for a new link</Link>
  if (done) return <Frame title="Password changed" sub="Every device was signed out." foot={null}><Link className="btn primary" to="/login">Sign in</Link></Frame>
  if (!token) return <Frame title="This link is incomplete" sub="Open the full link from your email, or ask for a new one." foot={again}><div /></Frame>
  return (
    <Frame title="Choose a new password" sub="You will be signed out on every device." foot={again}>
      <form className="col" onSubmit={s.run}>
        <label className="f">New password<input type="password" required minLength={10} autoFocus autoComplete="new-password" value={f.a} onChange={(e) => setF({ ...f, a: e.target.value })} /><span className="hint">At least 10 characters.</span></label>
        <label className="f">Repeat it<input type="password" required minLength={10} autoComplete="new-password" value={f.b} onChange={(e) => setF({ ...f, b: e.target.value })} /></label>
        {s.error && <div className="err">{s.error}</div>}
        <button className="btn primary" disabled={s.busy}>{s.busy ? 'Saving…' : 'Change password'}</button>
      </form>
    </Frame>
  )
}

export function Signup() {
  const { status, signIn } = useAuth()
  const nav = useNavigate()
  const [meta, setMeta] = useState(null)
  const [f, setF] = useState({ name: '', org_name: '', email: '', password: '' })
  useEffect(() => { api.get('/v1/meta', { token: null }).then(setMeta).catch(() => setMeta({ signup_open: true })) }, [])
  const [made, setMade] = useState(null)
  const s = useSubmit(async () => { setMade(await api.post('/v1/auth/signup', f, { token: null })) })
  if (made) return <SaveCode code={made.recovery_code} onDone={() => { signIn(made); nav('/') }} />
  if (status === 'in') return <Navigate to="/" replace />
  if (!meta) return <Loading />
  if (!meta.signup_open) {
    return (
      <Frame title="Invitation only" sub="Self-service sign-up is closed on this deployment." foot={<>Already have an account? <Link to="/login">Sign in</Link></>}>
        <div className="note">Ask your administrator for an invitation link.</div>
      </Frame>
    )
  }
  return (
    <Frame title="Create your free account" sub="For individuals and teams. No company or payment details needed." foot={<>Already have an account? <Link to="/login">Sign in</Link></>}>
      <AccountForm f={f} setF={setF} s={s} />
      <div className="col" style={{ marginTop: 12 }}><GuestButton /></div>
    </Frame>
  )
}

export function Invite() {
  const { token } = useParams()
  const { signIn } = useAuth()
  const nav = useNavigate()
  const [inv, setInv] = useState(null)
  const [bad, setBad] = useState('')
  const [f, setF] = useState({ name: '', password: '' })
  useEffect(() => { api.get(`/v1/auth/invite/${token}`, { token: null }).then(setInv).catch((e) => setBad(e.message)) }, [token])
  const [made, setMade] = useState(null)
  const enter = (r) => { signIn(r); nav('/') }
  const s = useSubmit(async () => {
    const r = await api.post('/v1/auth/accept-invite', { token, ...f }, { token: null })
    if (r.recovery_code) setMade(r)
    else enter(r)
  })
  if (made) return <SaveCode code={made.recovery_code} onDone={() => enter(made)} />
  if (bad) return <Frame title="Invitation unavailable" sub={bad} foot={<Link to="/login">Go to sign in</Link>}><div /></Frame>
  if (!inv) return <Loading />
  return (
    <Frame title={`Join ${inv.org_name}`} sub={`You were invited as ${inv.role}. Account: ${inv.email}`} foot={<Link to="/login">Back to sign in</Link>}>
      <form className="col" onSubmit={s.run}>
        {!inv.has_account && <label className="f">Your name<input required value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} /></label>}
        <label className="f">{inv.has_account ? 'Your existing password' : 'Choose a password'}
          <input type="password" required minLength={inv.has_account ? 1 : 10} value={f.password} onChange={(e) => setF({ ...f, password: e.target.value })} />
        </label>
        {s.error && <div className="err">{s.error}</div>}
        <button className="btn primary" disabled={s.busy}>{s.busy ? 'Joining…' : 'Accept invitation'}</button>
      </form>
    </Frame>
  )
}
