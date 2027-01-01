import { LuauState } from 'luau-web';
import { program, type Input } from './rules';

export async function evaluate(input: Input): Promise<unknown> {
  const source = program(input);
  const state = await LuauState.createAsync();
  try {
    return await state.loadstring(source, 'template', true)();
  } finally {
    state.destroy();
  }
}
