import { ErrorCode } from '@typeport/duplex-core';
import { ChannelError } from '@typeport/duplex-transport';

import { HandshakeDenial, type HandshakeHandler } from '@typeport/duplex-provider';
import * as service from '@typeport/duplex-test-support/fixtures/login.provider';

type Handler = HandshakeHandler<service.Credentials, service.Session>;

function createThrowingHandler(error: Error): Handler {
  return {
    routeHandshake: () => {
      throw error;
    }
  };
}

export function denialCases() {
  const denial = HandshakeDenial.create(service.Denial.WrongToken);
  const delegate: Handler = { routeHandshake: (_open, next) => next() };

  return [
    { name: 'a thrown denial', handlers: [createThrowingHandler(denial)], reason: ErrorCode.Denial },
    {
      name: 'a rejected denial',
      handlers: [{ routeHandshake: () => Promise.reject(denial) }],
      reason: ErrorCode.Denial
    },
    { name: 'a delegated denial', handlers: [delegate, createThrowingHandler(denial)], reason: ErrorCode.Denial },
    {
      name: 'a rejection',
      handlers: [createThrowingHandler(ChannelError.reject(ErrorCode.Overload))],
      reason: ErrorCode.Overload
    },
    {
      name: 'an error with a refusal property',
      handlers: [createThrowingHandler(Object.assign(new Error('forged'), { refusal: service.Denial.WrongToken }))],
      reason: ErrorCode.HandlerFailure
    }
  ];
}
