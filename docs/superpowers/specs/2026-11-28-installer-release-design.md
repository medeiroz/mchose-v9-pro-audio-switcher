# Instalador, CI e releases automáticas

Data: 2026-11-28 · Status: aprovado ("aprovo, pode ser publico")

## Intenção

Distribuir o programa por um instalador de Windows publicado no GitHub, com a versão numerada
automaticamente, repetindo o padrão do projeto Kalkan Monitor.

Fora do escopo: outros sistemas, atualização automática dentro do programa e assinatura digital.

## Abordagens consideradas

| Abordagem | Troca |
|---|---|
| `v0.1.N` a cada push na `main` (escolhida) | Simples e já usada no Kalkan; o número não diz o tipo de mudança |
| Versão calculada pelas mensagens de commit | Mais expressiva; mais peças para manter |
| Tag criada à mão | Não é automática |

Instalador: Inno Setup, como no Kalkan. MSI (WiX) e NSIS não trazem vantagem aqui.

## Decisões

- **CI:** testes e `clippy -D warnings` em Windows a cada push e pull request.
- **Release:** cada push na `main` testa, monta o instalador e publica a release `v<MAJOR.MINOR>.<N>`,
  com `MAJOR.MINOR` vindo do `Cargo.toml` e `N` do número da execução. Pushes que mudam só
  documentação (`**.md`, `docs/**`) não geram versão. Uma tag `v*` enviada à mão publica aquela
  versão; execução manual gera só o artefato.
- **Versão no programa:** o `.exe` e o instalador levam o número da release e o ícone do programa.
- **Instalador:** `MchoseAudioSwitcher-Setup-<versão>.exe`, em português, sem administrador, em
  `%LOCALAPPDATA%\Programs`, com atalho no menu Iniciar.
  - Fecha o programa antes de copiar; ao terminar, oferece abri-lo.
  - Instalação nova liga "Iniciar com o Windows"; atualização mantém a escolha do usuário e aponta a
    inicialização para o programa instalado.
  - A desinstalação fecha o programa e remove a inicialização; as configurações em
    `%APPDATA%\mchose-v9-pro-audio-switcher` ficam.
- **Instalador testado:** na release, o instalador é instalado e desinstalado na máquina do GitHub
  antes de publicar.
- **Repositório público**, com licença MIT, aviso de que não é um produto da MCHOSE e o selo
  "Made with Slint" no README (exigência da licença gratuita da biblioteca da janela).
- Antes da primeira release: remover o script PowerShell antigo e a inicialização dele, reescrever o
  README, revisar o código, juntar na `main` e enviar.

## A critério de quem implementa

Nomes de arquivos, passos dos workflows e como o ícone é embutido.
