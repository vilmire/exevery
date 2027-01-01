import type { MockBridgeOptions } from './mockBridge';
import type { BridgeEvent, ContainerConfig, ExeveryBridge, SetContainerConfigRequest } from './types';

export type BridgeRequest = <T>(path: string, init?: RequestInit, timeoutMs?: number) => Promise<T>;
export type BridgePost = <T>(path: string, body: unknown, request: BridgeRequest, timeoutMs?: number) => Promise<T>;
/** The environments of the fixtures. */
export interface MockStore {
  config(instanceId: string): ContainerConfig;
  readonly options: MockBridgeOptions;
  emit(event: BridgeEvent): void;
  /** Asked before a program is added or opened; throws to refuse it. */
  beforeOpening(check: (target: string, slug?: string) => void): void;
  configs(): { instance_id: string; config: ContainerConfig }[];
}
type Routes = (request: BridgeRequest, post: BridgePost) => Partial<ExeveryBridge>;
type MockRoutes = (store: MockStore) => Partial<ExeveryBridge>;
type MockSettings = (config: ContainerConfig, request: SetContainerConfigRequest) => void;

const routes: Routes[] = [];
const mocks: MockRoutes[] = [];
const settings: MockSettings[] = [];

/** Adds calls to every bridge made from now on: the shell's, and the fixtures'. `setting` keeps what the added settings of an environment change there. */
export function registerBridgeRoutes(real: Routes, mock: MockRoutes, setting?: MockSettings): void {
  routes.push(real);
  mocks.push(mock);
  if (setting) settings.push(setting);
}

export const addedRoutes = (request: BridgeRequest, post: BridgePost): Partial<ExeveryBridge> =>
  Object.assign({}, ...routes.map((add) => add(request, post)));
export const addedMockRoutes = (store: MockStore): Partial<ExeveryBridge> => Object.assign({}, ...mocks.map((add) => add(store)));
export const applyMockSettings: MockSettings = (config, request) => settings.forEach((set) => set(config, request));
