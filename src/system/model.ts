export type Settings = {
  office:string; township:string; region:string; phone:string; address:string;
  animation:boolean; lowPerformance:boolean; paper:"A4"|"A5"|"Letter"; printer:string;
  automatic:boolean; backupTime:string; retention:number; pinned:string[];
};

export type Status = {
  settings:Settings; shortcuts:[string,string,string][]; dataDirectory:string;
  backupDirectory:string; cipherVersion:string; schemaVersion:number; appVersion:string; tempFiles:number;
};

export const date = (value:string|null) => value ? new Date(value).toLocaleString("zh-CN",{hour12:false}) : "—";

export function fileSize(bytes:number|null) {
  if(bytes===null)return "—";
  if(bytes<1024)return bytes+" B";
  if(bytes<1024**2)return (bytes/1024).toFixed(1)+" KiB";
  if(bytes<1024**3)return (bytes/1024**2).toFixed(1)+" MiB";
  return (bytes/1024**3).toFixed(1)+" GiB";
}
