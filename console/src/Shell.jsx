import { useEffect, useState } from 'react'
import { Link, NavLink, useLocation, useNavigate } from 'react-router-dom'
import { useAuth } from './auth.jsx'
import Icon, { Logo } from './icons.jsx'
import { Badge, ErrorBoundary } from './ui.jsx'

const NAV = [
  ['/', 'Overview', 'home', true],
  ['/streams', 'Streams', 'stream'],
  ['/records', 'Records', 'list'],
  ['/evidence', 'Evidence', 'doc'],
  ['/verify', 'Verify', 'shield'],
  ['/quickstart', 'Quickstart', 'code'],
  ['/settings', 'Settings', 'cog'],
]
const MORE = [
  ['/api-keys', 'API keys', 'key'],
  ['/team', 'Team', 'users'],
  ['/billing', 'Plan & usage', 'card'],
  ['/permissions', 'Permissions', 'shield'],
  ['/activity', 'Audit trail', 'check'],
  ['/enterprise', 'Enterprise', 'op'],
]
const NavItem = ([to, label, icon, end]) => (
  <NavLink key={to} to={to} end={!!end} className={({ isActive }) => (isActive ? 'active' : '')}>
    <Icon name={icon} />{label}
  </NavLink>
)

function useTheme() {
  const [theme, setTheme] = useState(() => {
    try { return localStorage.getItem('hsip_prove_theme') || 'auto' } catch { return 'auto' }
  })
  useEffect(() => {
    const r = document.documentElement
    theme === 'auto' ? r.removeAttribute('data-theme') : r.setAttribute('data-theme', theme)
    try { localStorage.setItem('hsip_prove_theme', theme) } catch { /* storage blocked */ }
  }, [theme])
  return [theme, () => setTheme((t) => (t === 'auto' ? 'dark' : t === 'dark' ? 'light' : 'auto'))]
}

function GuestBanner({ endsAt }) {
  const hours = Math.max(1, Math.ceil((endsAt - Date.now()) / 3600000))
  return (
    <div className="note warn row wrap" style={{ marginBottom: 16 }}>
      <span className="grow">Guest pass: this workspace and its records are deleted in about {hours} hour{hours === 1 ? '' : 's'}. Stay in this browser, signing out ends the pass.</span>
      <Link className="btn sm primary" to="/claim">Keep it, create a free account</Link>
    </div>
  )
}

export default function Shell({ children }) {
  const { user, orgs, org, orgId, switchOrg, signOut } = useAuth()
  const [open, setOpen] = useState(false)
  const [theme, cycleTheme] = useTheme()
  const loc = useLocation()
  const nav = useNavigate()
  useEffect(() => setOpen(false), [loc.pathname])
  const [more, setMore] = useState(false)
  // The section stays open while you are on one of its pages.
  const inMore = MORE.some(([to]) => loc.pathname.startsWith(to))
  const showMore = more || inMore
  const hasOperator = (() => { try { return !!sessionStorage.getItem('hsip_operator') } catch { return false } })()

  return (
    <div className="shell">
      <aside className={`side ${open ? 'open' : ''}`} aria-label="Primary">
        <div className="brand"><Logo /><div>HSIP<small>Proof-of-record platform</small></div></div>
        {orgs.length > 1 ? (
          <select className="orgpick" value={orgId || ''} onChange={(e) => { switchOrg(e.target.value); nav('/') }} aria-label="Organization">
            {orgs.map((o) => <option key={o.id} value={o.id}>{o.name}</option>)}
          </select>
        ) : (
          <div className="orgpick" style={{ fontWeight: 600 }}>{org?.name}</div>
        )}
        <nav className="nav">
          {NAV.map(NavItem)}
          <button className="nav-more" aria-expanded={showMore} aria-controls="nav-more" disabled={inMore} onClick={() => setMore((m) => !m)}>
            {showMore ? '▾' : '▸'} More
          </button>
          {showMore && <div id="nav-more">{MORE.map(NavItem)}</div>}
          {hasOperator && (
            <div>
              <div className="nav-group">Platform</div>
              <NavLink to="/operator"><Icon name="op" />Operator</NavLink>
            </div>
          )}
        </nav>
        <div className="side-foot">
          <div className="who truncate">{user?.name}</div>
          <div className="truncate" style={{ opacity: 0.7 }}>{user?.guest_expires_at ? '24-hour pass' : user?.email}</div>
          <div className="row" style={{ marginTop: 6 }}>
            <button onClick={cycleTheme}>Theme: {theme}</button>
            <button className="right" onClick={() => (!user?.guest_expires_at || window.confirm('You cannot come back to a guest workspace after signing out. Sign out?')) && signOut().then(() => nav('/'))}>Sign out</button>
          </div>
        </div>
      </aside>
      <div className="main">
        <div className="topbar">
          <button className="btn ghost menu-btn" onClick={() => setOpen((o) => !o)} aria-label="Open menu"><Icon name="menu" /></button>
          <div className="titles grow">
            <strong>{org?.name}</strong>
            <span className="sub"> · {org?.plan ? org.plan.charAt(0).toUpperCase() + org.plan.slice(1) : ''} plan</span>
          </div>
          <Badge kind="brand">{org?.role}</Badge>
        </div>
        <main className="content">{user?.guest_expires_at && <GuestBanner endsAt={user.guest_expires_at} />}{user?.no_recovery_code && !user.guest_expires_at && loc.pathname !== '/settings' && (
          <div className="note warn row wrap" style={{ marginBottom: 16 }}>
            <span className="grow">You have no recovery code. Without one, a forgotten password locks you out for good.</span>
            <Link className="btn sm primary" to="/settings">Make one</Link>
          </div>
        )}<ErrorBoundary key={loc.pathname}>{children}</ErrorBoundary></main>
      </div>
    </div>
  )
}
