import { lazy, Suspense, useLayoutEffect, useRef, useState } from "react";
import { NavLink, Navigate, Route, Routes, useLocation } from "react-router-dom";
import { Archives } from "./archives/Archives";
import Home, { Search } from "./home/Home";
import { version } from "../package.json";
import { productName } from "../src-tauri/tauri.conf.json";
import { moduleGroups } from "./modules";
import { SpreadsheetPage } from "./spreadsheets/SpreadsheetPage";
import { SpecialtyPage } from "./specialty/SpecialtyPage";
import "./workbench.css";

const OfficeRoute = lazy(() => import("./office"));
const SystemRoute = lazy(() => import("./system"));

export function App() {
  const { pathname } = useLocation();
  const home = pathname === "/";
  const currentGroup = moduleGroups.find(group => group.entries.some(([path]) => path === pathname))?.title;
  const [picked, setPicked] = useState<{ path: string; group: string }>();
  const openGroup = picked?.path === pathname ? picked.group : currentGroup;
  const main = useRef<HTMLElement>(null);
  useLayoutEffect(() => { if (main.current) main.current.scrollTop = 0; }, [pathname]);
  return (
    <div className={home ? "app app-home" : "app app-workbench"}>
      <a className="skip" href="#main-content" onClick={(event) => {
        event.preventDefault();
        document.getElementById("main-content")?.focus();
      }}>跳到主内容</a>
      <header className="top"><div className="mark" aria-hidden="true" />{productName} <span>V{version}</span>
        {!home && <div className="workbench-global" key={pathname}><Search dismissOnOpen /></div>}
        {!home && <span className="workbench-local"><i aria-hidden="true" />本机工作台</span>}
      </header>
      <aside className="sidebar">
        <nav aria-label="业务导航">
          {moduleGroups.map(({ title, entries }, index) => {
            const expanded = home || entries.length === 1 || openGroup === title;
            const linksId = "nav-links-" + index;
            return <section key={title} aria-label={title}>
              {home ? <h2>{title}</h2> : entries.length > 1 && <h2>
                <button className="workbench-nav-group" type="button" aria-expanded={expanded} aria-controls={linksId}
                  data-current={currentGroup === title} onClick={() => setPicked({ path: pathname, group: expanded ? "" : title })}>
                  <span>{title}</span><b aria-hidden="true">{expanded ? "−" : "+"}</b>
                </button>
              </h2>}
              <div id={linksId} hidden={!expanded}>
                {entries.map(([path, name]) => <NavLink key={path} to={path} end onClick={() => setPicked(undefined)}>{name}</NavLink>)}
              </div>
            </section>;
          })}
        </nav>
      </aside>
      <main id="main-content" ref={main} tabIndex={-1}>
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
