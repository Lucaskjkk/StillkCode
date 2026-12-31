import {
  CartesianGrid,
  Legend,
  Line,
  LineChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";

export default function ExperimentChart({
  data,
  keys,
}: {
  data: Record<string, number>[];
  keys: string[];
}) {
  return (
    <ResponsiveContainer width="100%" height={280}>
      <LineChart data={data} margin={{ top: 8, right: 12, left: 0, bottom: 4 }}>
        <CartesianGrid stroke="#222" />
        <XAxis dataKey="step" stroke="#8f8f8f" minTickGap={28} interval="preserveStartEnd" tick={{ fontSize: 11 }} />
        <YAxis stroke="#8f8f8f" width={36} tick={{ fontSize: 11 }} />
        <Tooltip />
        <Legend />
        {keys.map((key, idx) => (
          <Line
            key={key}
            type="monotone"
            dataKey={key}
            stroke={["#e6e8ec", "#c4b48a", "#8fbfa3", "#c98989"][idx % 4]}
            strokeDasharray={key.endsWith("accuracy") ? "6 4" : undefined}
            dot={false}
          />
        ))}
      </LineChart>
    </ResponsiveContainer>
  );
}
