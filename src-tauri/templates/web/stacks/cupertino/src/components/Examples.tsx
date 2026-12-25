import { useState } from "react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { SegmentedControl } from "@/components/ui/segmented-control";

const orders = { day: "42", week: "296", month: "1.284" };

export function Examples() {
  const [period, setPeriod] = useState<keyof typeof orders>("week");
  return (
    <section className="flex flex-col gap-6">
      <div className="flex items-center gap-3">
        <h2 className="font-semibold">Componentes</h2>
        <Badge>Prontos para usar</Badge>
      </div>
      <SegmentedControl value={period} onValueChange={setPeriod} />
      <div className="grid gap-4 sm:grid-cols-2">
        <Card label="Pedidos" value={orders[period]} />
        <Card label="Tempo médio de entrega" value="2 dias" />
      </div>
      <div className="flex flex-col gap-2">
        <label htmlFor="email" className="text-sm font-medium">
          E-mail
        </label>
        <Input id="email" type="email" placeholder="nome@exemplo.com" />
      </div>
      <div className="flex flex-wrap gap-3">
        <Button>Salvar</Button>
        <Button variant="secondary">Cancelar</Button>
        <Button variant="ghost" render={<a href="#dados" />}>
          Ver dados de exemplo
        </Button>
      </div>
    </section>
  );
}
