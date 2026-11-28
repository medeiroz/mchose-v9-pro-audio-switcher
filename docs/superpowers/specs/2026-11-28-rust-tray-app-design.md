# Trocador de áudio do MCHOSE V9 PRO em Rust

Data: 2026-11-28 · Status: aguardando aprovação

## Intenção

Substituir o script PowerShell por um programa em Rust, na bandeja do Windows, com interface leve e
**consumo mínimo de recursos enquanto roda** (memória e processador). O tamanho do executável não é
um critério. Referência de qualidade: o projeto `kalkan-monitor-rs`.

Medições de 2026-11-27/28: o script atual usa 80 MB de memória privada; o Kalkan Monitor, 9,4 MB.

## Objetivos

1. Trocar **alto-falante e microfone** quando o headset liga ou desliga.
2. Permitir desligar a troca automática.
3. Permitir escolher, para cada um, o que usar com o headset desligado.
4. Ficar na bandeja, com uma janela simples de configuração.
5. Consumir o mínimo possível parado.

## Fora do escopo

Outros modelos de headset; Linux e macOS; nível de bateria; esconder o headset da lista do Windows;
instalador, atualização automática e releases no GitHub.

Seria uma falha, mesmo funcionando: consultar o receptor ou os dispositivos em intervalos regulares,
mudar uma saída que o usuário escolheu manualmente, ou rodar junto com o script antigo.

## Comportamento

### Opções com o headset desligado

Uma lista para o alto-falante e outra para o microfone:

- **O que estava antes** (opção inicial): o dispositivo em uso antes de o headset ser ativado.
- Um dispositivo específico entre os disponíveis.

### Ao ligar o headset

1. Memorizar o alto-falante e o microfone padrão atuais, se não forem os do headset. O Windows tem
   três papéis de padrão (console, multimídia, comunicação); cada um é memorizado separadamente.
2. Definir o headset como padrão, nos três papéis, para alto-falante e microfone.

### Ao desligar o headset

Avaliar alto-falante e microfone separadamente:

1. Para cada papel, só trocar se o padrão atual for o do headset.
2. Destino: o dispositivo escolhido; com "O que estava antes", o memorizado para o papel.
3. Se o destino não estiver disponível: o memorizado; se também não, outro dispositivo ativo que não
   seja o headset. Se não houver nenhum, não trocar e registrar no log.

A memória é gravada em disco e vale após reiniciar.

### Casos de borda

| Situação | Resultado |
|---|---|
| Início do programa e reconexão do receptor | Pergunta o estado ao receptor e aplica a resposta; três perguntas sem resposta (500 ms cada) significam desligado; se a pergunta não puder ser enviada, fica "aguardando sinal" e nada muda |
| Troca automática desligada | Estado do headset continua visível; nenhuma troca; a memória não muda |
| Troca automática religada | Passa a valer no próximo sinal |
| Receptor desconectado | Estado "receptor não encontrado"; volta sozinho quando reconectado |
| PC volta da suspensão | A escuta é retomada sozinha e o estado é perguntado de novo, como no início |
| Dispositivo escolhido ausente | Continua na lista, marcado como indisponível; a escolha é preservada |

### Sinais do receptor

Receptor USB `VID_291D&PID_385D`, canal HID `MI_00&COL05`, relatórios de 64 bytes. A única
escrita é a consulta de bateria do app oficial (`55-65-01`), a cada conexão e quando o usuário abre a
janela ou passa o mouse no ícone; a resposta vem como
`55-65-<bateria>-<situação>` e, com o headset desligado, o receptor não responde. Significado observado em vários ciclos e conferido no código web
do app oficial:

| Início | Estado |
|---|---|
| `55-65-00` | desligado |
| `55-65-xx-1A` (adormecido) | desligado |
| `55-11-01` | ligado |
| `55-65-xx` (xx > 0, outra situação) | ligado |

Outras mensagens são ignoradas. Mensagens repetidas do mesmo estado não geram nova troca.

## Interface

Textos em português.

### Janela

```
┌─ MCHOSE V9 PRO ──────────────────────────── × ┐
│ Headset: ● ligado · bateria 100%              │
│ [✓] Troca automática                          │
│                                               │
│ Com o headset desligado, usar:                │
│   Alto-falante  [ O que estava antes       ▾ ]│
│   Microfone     [ O que estava antes       ▾ ]│
│                                               │
│ [✓] Iniciar com o Windows                     │
└───────────────────────────────────────────────┘
```

As alterações valem imediatamente, sem botão de salvar. As listas e o estado se atualizam com a
janela aberta.

### Bandeja

- Ícone diferente para headset ligado e desligado (cinza também quando o estado é desconhecido).
- A dica do ícone e a janela mostram a bateria enquanto o headset está ligado. O nível vem dos
  relatórios do receptor; abrir a janela ou passar o mouse no ícone pede um valor novo.
- Clique esquerdo: abre a janela.
- Clique direito: Abrir · Troca automática (marcável) · Sair.
- Abrir o programa de novo, com ele já rodando, mostra a janela.
- Fechar a janela mantém o programa na bandeja.

### Inicialização

Entrada em `HKCU\...\CurrentVersion\Run`, sem administrador, com `--tray` (inicia sem janela).
Marcada por padrão na primeira execução, como no Kalkan Monitor.

## Abordagens

### Interface (escolhida pelo usuário)

| Opção | Troca |
|---|---|
| A) Só menu na bandeja | Menor consumo; pouco espaço para configurar |
| **B) Menu e janela em Slint** (escolhida) | Mais visual; mais código e memória com a janela |

### Processos (proposta, a confirmar nesta aprovação)

| Opção | Troca |
|---|---|
| **1) Um executável, janela em processo separado** (recomendada) | O processo da bandeja nunca carrega o Slint; fechar a janela encerra o processo dela e libera toda a memória. Exige comunicação entre os dois |
| 2) Um só processo, como o Kalkan | Mais simples; depois de aberta a janela, parte da memória permanece ocupada |

Na opção 1: o processo da bandeja é o único que escuta o receptor e troca dispositivos. O processo da
janela (`--window`) edita as configurações, avisa o da bandeja e lê o estado publicado por ele. Só há
uma janela por vez, e "Sair" fecha as duas.

## Consumo

Metas a medir no processo da bandeja, em compilação release:

- Processador: nenhum trabalho parado. Sem temporizadores; só reage a relatórios do receptor e a
  avisos do Windows (dispositivos de áudio, USB, menu).
- Memória privada: até 5 MB.
- Janela aberta: sem meta fixa; ao fechar, o processo dela deixa de existir.

Se uma meta não for atingida, informar o valor medido e a causa antes de dar o trabalho por concluído.

## Técnica

- Rust, toolchain instalada (`x86_64-pc-windows-gnu`), no repositório atual.
- Slint 1.18.1 com renderizador por software; `tray-icon`; mesmo perfil de release do Kalkan
  (`lto`, `codegen-units = 1`, `strip`, `panic = "abort"`, `opt-level = "s"`).
- Dispositivos de áudio pela API Core Audio, com avisos de mudança (`IMMNotificationClient`).
- Troca do padrão pela interface `IPolicyConfig`, não documentada: uma atualização do Windows pode
  quebrá-la. Falhas vão para o log e aparecem na janela.
- Dispositivos são guardados pelo identificador do Windows e pelo nome; se o identificador mudar, vale
  o nome.
- Configuração e memória em `%APPDATA%\mchose-v9-pro-audio-switcher\`, com um log de tamanho limitado.
- Identificadores no código em inglês.

## Verificação

- Testes automáticos, sem hardware: leitura dos sinais e regras de troca (todos os casos acima), com
  dispositivos simulados.
- Teste manual com o headset: ligar e desligar com cada opção, reconectar o receptor, reiniciar.
- Medição de memória e processador, comparada às metas.

## Migração

Depois do teste manual aprovado: encerrar o script, apagar `Troca Audio Headset.lnk`, instalar o
executável em `%LOCALAPPDATA%\Programs\mchose-v9-pro-audio-switcher\` e atualizar o README. O
`troca-audio.ps1` sai do repositório; o `escutar-receptor.ps1` fica como diagnóstico.

## Fica a cargo de quem constrói

Organização dos módulos, forma de comunicação entre os processos, desenho dos ícones, bibliotecas de
acesso ao Windows e formato dos arquivos de configuração e log.
