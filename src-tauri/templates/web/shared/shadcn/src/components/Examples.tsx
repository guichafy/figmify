import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button, buttonVariants } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";

export function Examples() {
  return (
    <section className="flex flex-col gap-6">
      <div className="flex items-center gap-3">
        <h2 className="font-semibold">Componentes</h2>
        <Badge>Prontos para usar</Badge>
      </div>
      <div className="grid gap-4 sm:grid-cols-2">
        <Card>
          <CardHeader>
            <CardTitle>Pedidos</CardTitle>
            <CardDescription>Total deste mês</CardDescription>
          </CardHeader>
          <CardContent>1.284</CardContent>
        </Card>
        <Card>
          <CardHeader>
            <CardTitle>Entregas</CardTitle>
            <CardDescription>Tempo médio nos últimos 30 dias</CardDescription>
          </CardHeader>
          <CardContent>2 dias</CardContent>
        </Card>
      </div>
      <Alert>
        <AlertTitle>Cores e medidas</AlertTitle>
        <AlertDescription>
          <p>
            Os valores ficam em <code>src/styles/theme.css</code>.
          </p>
        </AlertDescription>
      </Alert>
      <div className="flex flex-col gap-2">
        <Label htmlFor="email">E-mail</Label>
        <Input id="email" type="email" placeholder="nome@exemplo.com" />
      </div>
      <div className="flex flex-wrap gap-3">
        <Button>Salvar</Button>
        <Button variant="outline">Cancelar</Button>
        <a href="#dados" className={buttonVariants({ variant: "link" })}>
          Ver dados de exemplo
        </a>
      </div>
    </section>
  );
}
