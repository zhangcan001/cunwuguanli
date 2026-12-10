export type ArchiveKind = "residents" | "households";
export type Row = {
  id: string; number: string; name: string; status: string; secondary: string | null;
  address: string | null; age: number | null; memberCount: number | null; birthDate: string | null;
  gender: string | null; residenceStatus: string | null; idMask: string | null; phoneMask: string | null;
};
export type Page = { rows: Row[]; more: boolean };
export type Member = {
  id: string; residentId: string; number: string; name: string; relationship: string; head: boolean;
};
export type HouseInput = { number: string; name: string; address: string; remarks: string };
export type ResidentInput = {
  number: string; name: string; gender: string; birthDate: string; status: string;
  registeredAddress: string; currentAddress: string; hukouType: string; hukouStatus: string;
  residenceStatus: string; educationLevel: string; occupation: string; remarks: string;
};
type History = [string, string, string, string][];
export type Residence = ResidentInput & {
  idMask: string | null; phoneMask: string | null; identityReview: boolean; history: History;
  memberships: [string, string, string, string, string | null][];
  partyBadge: "confirmed" | "listed" | null;
  cardIdentity?: string;
};
export type House = HouseInput & {
  status: string; members: Member[]; history: History;
  terms: [string, string, string, string, string | null][];
};

export const emptyHouse: HouseInput = { number: "", name: "", address: "", remarks: "" };
export const emptyResident: ResidentInput = {
  number: "", name: "", gender: "unknown", birthDate: "", status: "active",
  registeredAddress: "", currentAddress: "", hukouType: "", hukouStatus: "", residenceStatus: "",
  educationLevel: "", occupation: "", remarks: "",
};
export const labels: Record<string, string> = {
  active: "正常", merged: "已并户", moved_out: "迁出", deceased: "死亡", unknown: "未填写",
  female: "女", male: "男", registration: "建档", birth: "出生", death: "死亡", move_in: "迁入",
  move_out: "迁出", correction: "资料修改", head: "户主", spouse: "配偶", child: "子女", parent: "父母",
  sibling: "兄弟姐妹", other: "其他", split: "分户", merge: "并户", adjust: "调整成员", head_change: "变更户主",
};
export const label = (code: string | null | undefined) => code ? labels[code] ?? code : "—";

export function errorText(error: unknown) {
  return typeof error === "string" ? error : "操作失败，请重试。";
}
