# Troca de áudio do headset

Muda a saída de som do Windows quando o headset **MCHOSE V9 PRO** liga ou desliga.

| Headset | Saída padrão |
|---|---|
| Liga | Headset |
| Desliga | Echo Dot; se indisponível, o monitor VG34WQML5A |

Se o som já estiver em outra saída quando o headset desligar, nada muda. O microfone não é alterado.

## Arquivos

| Arquivo | Função |
|---|---|
| `troca-audio.ps1` | O programa |
| `troca-audio.log` | Sinais recebidos e trocas feitas |
| `escutar-receptor.ps1` | Diagnóstico: mostra o que o receptor envia |

## Como funciona

O receptor USB (`VID_291D&PID_385D`) fica sempre conectado, então o Windows não sabe quando o headset desliga.
O canal HID `MI_00&COL05` envia mensagens quando o estado muda (significado deduzido por observação):

| Início da mensagem | Estado |
|---|---|
| `55-65-00` | desligou |
| `55-11-01` | ligou |
| `55-65-xx` (xx maior que 0) | ligado |

O programa apenas lê esse canal. A troca da saída usa a interface `IPolicyConfig` do Windows, que não é documentada.

## Uso

Inicia com o Windows pelo atalho `Troca Audio Headset.lnk` (abra com `shell:startup`).
O atalho aponta para esta pasta: se ela for movida ou renomeada, atualize o atalho.

Ver as saídas ativas sem trocar nada:

```powershell
powershell -NoProfile -ExecutionPolicy RemoteSigned -File .\troca-audio.ps1 -Listar
```

Para mudar a ordem das saídas, edite `$Reservas` no começo de `troca-audio.ps1` e reinicie o PC.

Diagnóstico (ligue e desligue o headset durante os 60 segundos):

```powershell
pwsh -NoProfile -File .\escutar-receptor.ps1 -Seconds 60
```

## Remover

1. Apague o atalho em `shell:startup`.
2. Reinicie o PC.
3. Apague esta pasta.
