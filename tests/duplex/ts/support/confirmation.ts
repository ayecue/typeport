import {
  type Confirm,
  UserRouter
} from '../../../../libs/duplex/ts/duplex-channel/test/calculator.client.generated.js';

export class ConfirmationRouter extends UserRouter {
  readonly questions: string[] = [];

  override handleConfirm(message: Confirm): boolean {
    this.questions.push(message.question);

    return message.question === 'divide 301 by 3?';
  }
}
