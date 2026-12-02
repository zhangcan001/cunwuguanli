import { invoke } from "@tauri-apps/api/core";
import { lazy, Suspense, useEffect, useState } from "react";
import { NavLink, Navigate, Route, Routes, useLocation } from "react-router-dom";
import { Archives } from "./archives/Archives";
import { Panel } from "./components";
import { moduleGroups } from "./modules";
import { SpreadsheetPage } from "./spreadsheets/SpreadsheetPage";
import { SpecialtyPage } from "./specialty/SpecialtyPage";

const OfficeRoute = lazy(() => import("./office"));
const officePaths = new Set(["/statistics","/archives","/documents","/ledgers","/print"]);

type Status =
  | { kind: "loading" }
  | { kind: "ready"; cipherVersion: string; schemaVersion: number }
  | { kind: "error"; message: string };

type StatusResponse = { cipherVersion: string; schemaVersion: number };

function StoragePanel() {
  const [status, setStatus] = useState<Status>({ kind: "loading" });
  useEffect(() => {
    let active = true;
    invoke<StatusResponse>("storage_status")
      .then((data) => { if (active) setStatus({ kind: "ready", ...data }); })
      .catch((error: unknown) => {
        if (active) {
          setStatus({ kind: "error", message: typeof error === "string" ? error : "桌面服务不可用。" });
        }
      });
    return () => { active = false; };
  }, []);

  return (
    <Panel title="本地加密存储">
      <div aria-live="polite">
        {status.kind === "loading" && <p>正在读取数据库状态…</p>}
        {status.kind === "error" && <p className="error">{status.message}</p>}
        {status.kind === "ready" && (
          <>
            <p className="ready">数据库已打开</p>
            <dl>
              <dt>加密引擎</dt><dd>SQLCipher {status.cipherVersion}</dd>
              <dt>数据库版本</dt><dd>{status.schemaVersion}</dd>
            </dl>
          </>
        )}
      </div>
    </Panel>
  );
}

function Home() {
  return (
    <div className="home">
      <header className="home-header"><h1>首页概览</h1><p>本地工作区 · P0 基础验证</p></header>
      <div className="home-grid">
        <section className="capsule-stage" aria-label="太空舱首页预留区域">
          <div className="capsule" aria-hidden="true"><div className="capsule-dome" /><div className="capsule-base" /></div>
          <div className="stage-note">太空舱驾驶舱将在 P6 接入业务统计。</div>
        </section>
        <StoragePanel />
      </div>
    </div>
  );
}

export function App() {
  const { pathname } = useLocation();
  return (
    <div className={pathname === "/" ? "app app-home" : "app"}>
      <a className="skip" href="#main-content" onClick={(event) => {
        event.preventDefault();
        document.getElementById("main-content")?.focus();
      }}>跳到主内容</a>
      <header className="top"><div className="mark" aria-hidden="true" />村务综合管理系统 <span>V1.0</span></header>
      <aside className="sidebar">
        <nav aria-label="业务导航">
          {moduleGroups.map(({ title, entries }) => (
            <section key={title}>
              <h2>{title}</h2>
              {entries.map(([path, name]) => <NavLink key={path} to={path} end>{name}</NavLink>)}
            </section>
          ))}
        </nav>
      </aside>
      <main id="main-content" tabIndex={-1}>
        <Routes>
          <Route path="/" element={<Home />} />
          <Route path="/residents" element={<Archives key="residents" kind="residents" />} />
          <Route path="/households" element={<Archives key="households" kind="households" />} />
          <Route path="/spreadsheet" element={<SpreadsheetPage />} />
          {moduleGroups.flatMap(({ title: groupTitle, entries }) => entries.filter(([path]) => path !== "/" && path !== "/residents" && path !== "/households" && path !== "/spreadsheet").map(([path, name]) => (
            <Route key={path} path={path} element={groupTitle === "专项业务" || groupTitle === "集体事务" ?
              <SpecialtyPage key={path} module={path.slice(1)} title={name} collective={groupTitle === "集体事务"} /> :
              officePaths.has(path) ? <Suspense fallback={<div className="business"><h1>{name}</h1></div>}>
                <OfficeRoute key={path} route={path}/>
              </Suspense> :
              <div className="business">
                <h1>{name}</h1>
                <Panel title="模块状态"><p>等待对应阶段实施。</p></Panel>
              </div>
            } />
          )))}
          <Route path="*" element={<Navigate to="/" replace />} />
        </Routes>
      </main>
    </div>
  );
}
