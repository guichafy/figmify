import { Button } from "@/components/ui/Button";
import { MetricCard } from "@/components/ui/MetricCard";
import { StatusBadge } from "@/components/ui/StatusBadge";
import { TextField } from "@/components/ui/TextField";

export function Examples() {
  return (
    <section className="flex flex-col gap-6">
      <div className="flex items-center gap-3">
        <h2 className="font-semibold">Componentes</h2>
        <StatusBadge tone="success">Prontos para usar</StatusBadge>
      </div>
      <div className="grid gap-4 sm:grid-cols-2">
        <MetricCard label="Pedidos no mês" value="1.284" delta="+12,4%" />
        <MetricCard label="Tempo médio de entrega" value="2 dias" />
      </div>
      <TextField label="E-mail" placeholder="nome@exemplo.com" />
      <div className="flex flex-wrap gap-3">
        <Button>Salvar</Button>
        <Button variant="secondary">Cancelar</Button>
        <Button variant="ghost">Saiba mais</Button>
      </div>
    </section>
  );
}
