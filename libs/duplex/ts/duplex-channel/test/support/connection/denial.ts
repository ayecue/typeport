import { ErrorCode } from '@typeport/duplex-core';
import { ChannelError } from '@typeport/duplex-transport';

import { OpenDenial, type OpenHandler } from '@typeport/duplex-provider';
import * as service from '../../login.provider.generated.js';

type Handler = OpenHandler<service.Credentials, service.Session>;

function createThrowingHandler(error: Error): Handler {
  return {
    routeOpen: () => {
      throw error;
    }
  };
}

export function denialCases() {
  const denial = OpenDenial.create(service.Denial.WrongToken);
  const delegate: Handler = { routeOpen: (_open, next) => next() };

  return [
    { name: 'a thrown denial', handlers: [createThrowingHandler(denial)], reason: ErrorCode.Denial },
    { name: 'a rejected denial', handlers: [{ routeOpen: () => Promise.reject(denial) }], reason: ErrorCode.Denial },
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
