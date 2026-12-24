import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Card from "@mui/material/Card";
import CardContent from "@mui/material/CardContent";
import Chip from "@mui/material/Chip";
import Stack from "@mui/material/Stack";
import TextField from "@mui/material/TextField";
import Typography from "@mui/material/Typography";

const metrics = [
  { label: "Pedidos no mês", value: "1.284" },
  { label: "Tempo médio de entrega", value: "2 dias" },
];

export function Examples() {
  return (
    <Stack component="section" spacing={3}>
      <Stack direction="row" spacing={1.5} sx={{ alignItems: "center" }}>
        <Typography variant="h6" component="h2">
          Componentes
        </Typography>
        <Chip label="Prontos para usar" color="success" size="small" />
      </Stack>
      <Box sx={{ display: "grid", gap: 2, gridTemplateColumns: { sm: "1fr 1fr" } }}>
        {metrics.map(({ label, value }) => (
          <Card key={label} variant="outlined">
            <CardContent>
              <Typography variant="body2" color="textSecondary">
                {label}
              </Typography>
              <Typography variant="h5" component="p">
                {value}
              </Typography>
            </CardContent>
          </Card>
        ))}
      </Box>
      <Alert severity="info">
        A cor da marca fica em <code>src/project.ts</code>. As demais cores e medidas ficam em{" "}
        <code>src/styles/theme.css</code> e <code>src/theme.ts</code>.
      </Alert>
      <TextField label="E-mail" type="email" placeholder="nome@exemplo.com" />
      <Stack direction="row" spacing={1.5} useFlexGap sx={{ flexWrap: "wrap" }}>
        <Button variant="contained">Salvar</Button>
        <Button variant="outlined" color="inherit">
          Cancelar
        </Button>
        <Button color="inherit" href="#dados">
          Ver dados de exemplo
        </Button>
      </Stack>
    </Stack>
  );
}
