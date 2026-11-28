# Posição da janela

Data: 2026-11-28 · Status: aprovado ("sim")

## Intenção

A janela deve abrir no canto inferior direito e, depois que o usuário a arrastar, abrir onde ele a
deixou.

## Abordagens consideradas

| Abordagem | Troca |
|---|---|
| Gravar quando o usuário solta a janela (escolhida) | Vale mesmo se o processo for encerrado à força |
| Gravar ao fechar a janela | Perde a posição quando **Sair** na bandeja encerra a janela |

## Decisões

- Sem posição gravada: canto inferior direito do monitor principal, acima da barra de tarefas, com uma
  pequena margem. Vale também depois de uma mudança de resolução.
- A posição é gravada ao fim de um arrasto, em `window.json`. Sobrevive a reinício e atualização.
- Posição gravada que saiu da tela (monitor desconectado, resolução menor): volta ao canto.
- Janela já aberta: clicar no ícone só a traz para a frente.
- Entra na mesma release dos dois idiomas.

## A critério de quem implementa

O tamanho da margem e como a posição é aplicada antes de a janela aparecer.
