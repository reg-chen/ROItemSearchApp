// Desktop composition root. Domain calculations remain in Core; controllers
// coordinate the existing presentation views, state and native IPC.
import {createStartupAnimation} from './presentation/startup-animation.js';
import {createWorkspaceState} from './controllers/workspace-state.js';
import {createWorkspaceUi} from './controllers/workspace-ui.js';
import {createProjectController} from './controllers/project-controller.js';
import {createToolsController} from './controllers/tools-controller.js';
import {createDamageController} from './controllers/damage-controller.js';
import {createEquipmentController} from './controllers/equipment-controller.js';
import {createProjectionController} from './controllers/projection-controller.js';
import {createWorkspaceController} from './controllers/workspace-controller.js';

const state=createWorkspaceState();
const ui=createWorkspaceUi({state});
const controllers={};
const startup=createStartupAnimation();
const context={state,ui,controllers,startup};
// Factories only declare their private state and methods. All cross-controller
// calls occur after this composition is complete, not during construction.
controllers.project=createProjectController(context);
controllers.tools=createToolsController(context);
controllers.damage=createDamageController(context);
controllers.equipment=createEquipmentController(context);
controllers.projection=createProjectionController(context);
controllers.workspace=createWorkspaceController(context);

export async function setNativeHost(host){
  startup.start();
  try{
    await controllers.project.setNativeHost(host);
    // No catalog or calculation capability: show the native status immediately.
    if(!state.host.status?.catalogReady||!host.characterStats)startup.finish();
  }catch(error){startup.finish();throw error;}
}
export const setQueryTransport=controllers.tools.setQueryTransport;
export const setReplayAdapter=controllers.tools.setReplayAdapter;
controllers.workspace.mount();
