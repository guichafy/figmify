export interface LaranjaKpiCardProps {
  label: string;
  value: string;
  change: string;
}

export function LaranjaKpiCard({ label, value, change }: LaranjaKpiCardProps) {
  return (
    <article className="laranja-kpi" aria-label={label}>
      <header>{label}</header>
      <strong>{value}</strong>
      <p><span>{change}</span> em relação ao mês anterior</p>
    </article>
  );
}
