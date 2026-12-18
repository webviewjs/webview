import { Application, type BrowserWindowOptions, type WebviewOptions } from '../../index.js';

const app = new Application({ activateIgnoringOtherApps: false });
const windowOptions: BrowserWindowOptions = { focused: false, alwaysOnTop: true, macosWindowLevel: 25 };
const window = app.createBrowserWindow(windowOptions);
const viewOptions: WebviewOptions = { acceptFirstMouse: true, focused: false };
window.createWebview(viewOptions);
window.setMacosWindowLevel(3);

// @ts-expect-error activation option must be a boolean
new Application({ activateIgnoringOtherApps: 'no' });
// @ts-expect-error window levels must be numbers
app.createBrowserWindow({ macosWindowLevel: 'status' });
// @ts-expect-error window levels must be numbers
window.setMacosWindowLevel('floating');
// @ts-expect-error first-mouse option must be a boolean
window.createWebview({ acceptFirstMouse: 'yes' });
// @ts-expect-error focus option must be a boolean
window.createWebview({ focused: 'no' });
