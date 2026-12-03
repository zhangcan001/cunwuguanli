import { lazy, Suspense } from "react";
import { NavLink, Navigate, Route, Routes, useLocation } from "react-router-dom";
import { Archives } from "./archives/Archives";
import Home from "./home/Home";
import { moduleGroups } from "./modules";
import { SpreadsheetPage } from "./spreadsheets/SpreadsheetPage";
import { SpecialtyPage } from "./specialty/SpecialtyPage";

const OfficeRoute = lazy(() => import("./office"));
const SystemRoute = lazy(() => import("./system"));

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
              <Suspense fallback={<div className="business"><h1>{name}</h1></div>}>
                {groupTitle === "系统管理" ? <SystemRoute key={path} route={path}/> : <OfficeRoute key={path} route={path}/>}
              </Suspense>
            } />
          )))}
          <Route path="*" element={<Navigate to="/" replace />} />
        </Routes>
      </main>
    </div>
  );
}
