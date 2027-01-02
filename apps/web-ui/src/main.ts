import { macPermissions } from './app/macPermissions';
import { addPart } from './app/parts';
import { startApp } from './start';

addPart(macPermissions());
void startApp();
