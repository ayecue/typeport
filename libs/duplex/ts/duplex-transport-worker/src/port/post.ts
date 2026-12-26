import { shareInRealm } from '../realm.js';

// A synchronous target can invoke a different port's receiver, which can itself post a reply.
export const PortPost = shareInRealm('post', () => {
  const idle = Symbol();
  const posting = Symbol();
  let callbackError: unknown = idle;

  return {
    rethrowCallbackError(error: unknown): never {
      if (callbackError !== idle) callbackError = error;
      throw error;
    },

    run(post: () => void): boolean {
      let previous = callbackError;

      callbackError = posting;
      try {
        post();

        return true;
      } catch (error) {
        if (!Object.is(error, callbackError)) return false;
        if (previous !== idle) previous = error;
        throw error;
      } finally {
        callbackError = previous;
      }
    }
  };
});
