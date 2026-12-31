import {
  Bar,
  BarChart,
  CartesianGrid,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";

export default function DatasetChart({ data }: { data: { name: string; count: number }[] }) {
  return (
    <ResponsiveContainer width="100%" height={180}>
      <BarChart data={data}>
        <CartesianGrid stroke="#222" />
        <XAxis dataKey="name" stroke="#8f8f8f" minTickGap={20} tick={{ fontSize: 11 }} />
        <YAxis stroke="#8f8f8f" />
        <Tooltip />
        <Bar dataKey="count" fill="#9aa3b2" />
      </BarChart>
    </ResponsiveContainer>
  );
}
