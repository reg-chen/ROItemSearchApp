// Desktop composition root. Domain calculations remain in Core; controllers
// coordinate the existing presentation views, state and native IPC.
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
const context={state,ui,controllers};
// Factories only declare their private state and methods. All cross-controller
// calls occur after this composition is complete, not during construction.
controllers.project=createProjectController(context);
controllers.tools=createToolsController(context);
controllers.damage=createDamageController(context);
controllers.equipment=createEquipmentController(context);
controllers.projection=createProjectionController(context);
controllers.workspace=createWorkspaceController(context);

export const setNativeHost=controllers.project.setNativeHost;
export const setQueryTransport=controllers.tools.setQueryTransport;
export const setReplayAdapter=controllers.tools.setReplayAdapter;
controllers.workspace.mount();
