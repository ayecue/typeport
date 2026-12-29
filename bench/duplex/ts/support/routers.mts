import { client, provider } from './calculator.mjs';

export class Adder extends provider.CalculatorRouter {
  override handleAdd(message: provider.Add): bigint {
    return message.a + message.b;
  }
}

export class Confirmer extends client.UserRouter {
  override handleConfirm(message: client.Confirm): boolean {
    return message.question.endsWith('?');
  }
}

export function createConfirm(bytes: number, character = 'x'): provider.Confirm {
  const width = Buffer.byteLength(character);
  const count = Math.floor((bytes - 1) / width);
  const padding = 'x'.repeat((bytes - 1) % width);

  return new provider.Confirm({ question: `${character.repeat(count)}${padding}?` });
}
