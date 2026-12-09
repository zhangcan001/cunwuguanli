import type { HouseInput, ResidentInput } from "./model";
import { label } from "./model";

export function Choice({ name, value, values, onChange }: {
  name: string; value: string; values: readonly string[]; onChange: (value: string) => void;
}) {
  const options = values.includes(value) ? values : [...values, value];
  return <label>{name}<select value={value} onChange={(e) => onChange(e.target.value)}>
    {options.map((code) => <option value={code} key={code}>{code ? label(code) : "全部"}</option>)}
  </select></label>;
}

export function HouseFields({ value, onChange }: { value: HouseInput; onChange: (input: HouseInput) => void }) {
  return <div className="archive-fields">
    <label>家庭编号<input value={value.number} required maxLength={64} onChange={(e) => onChange({ ...value, number: e.target.value })} /></label>
    <label>家庭名称<input value={value.name} required maxLength={100} onChange={(e) => onChange({ ...value, name: e.target.value })} /></label>
    <label>家庭住址<input value={value.address} maxLength={300} onChange={(e) => onChange({ ...value, address: e.target.value })} /></label>
    <label>备注<textarea value={value.remarks} maxLength={2000} onChange={(e) => onChange({ ...value, remarks: e.target.value })} /></label>
  </div>;
}

export const residentText = {
  name: "姓名", registeredAddress: "户籍地址", currentAddress: "现住址",
  hukouType: "户籍性质", hukouStatus: "户籍状态", residenceStatus: "居住状态", educationLevel: "文化程度", occupation: "职业",
} as const;

export function ResidentFields({ value, onChange }: { value: ResidentInput; onChange: (input: ResidentInput) => void }) {
  return <div className="archive-fields">
    <label>档案编号<input value={value.number} readOnly placeholder="保存后自动生成（LBC-0001 起）" /></label>
    {Object.entries(residentText).map(([field, title]) => {
      const key = field as keyof typeof residentText;
      return <label key={key}>{title}<input value={value[key]} required={key === "name"}
        maxLength={key.endsWith("Address") ? 300 : 100}
        onChange={(e) => onChange({ ...value, [key]: e.target.value })} /></label>;
    })}
    <Choice name="性别" value={value.gender} values={["unknown", "female", "male"]} onChange={(gender) => onChange({ ...value, gender })} />
    <label>出生日期<input type="date" value={value.birthDate} onChange={(e) => onChange({ ...value, birthDate: e.target.value })} /></label>
    <Choice name="人口状态" value={value.status} values={["active", "moved_out", "deceased"]} onChange={(status) => onChange({ ...value, status })} />
    <label>备注<textarea value={value.remarks} maxLength={2000} onChange={(e) => onChange({ ...value, remarks: e.target.value })} /></label>
  </div>;
}
