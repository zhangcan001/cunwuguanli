import Backup from "./Backup";
import History from "./History";
import Settings from "./Settings";
import "./system.css";

export default function SystemPage({route}:{route:string}) {
  if(route==="/backup")return <Backup/>;
  if(route==="/history")return <History/>;
  return <Settings/>;
}
