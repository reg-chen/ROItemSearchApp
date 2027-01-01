import test from 'node:test';
import assert from 'node:assert/strict';
import {createWorkspaceState} from '../ui/controllers/workspace-state.js';
import {createWorkspaceUi} from '../ui/controllers/workspace-ui.js';
import {createProjectController} from '../ui/controllers/project-controller.js';
import {createToolsController} from '../ui/controllers/tools-controller.js';
import {createDamageController} from '../ui/controllers/damage-controller.js';
import {createEquipmentController} from '../ui/controllers/equipment-controller.js';
import {createProjectionController} from '../ui/controllers/projection-controller.js';

test('workspace state is owned by one application instance, not a controller module singleton',()=>{
 const a=createWorkspaceState(), b=createWorkspaceState();
 a.host.client={name:'host A'};
 a.selection.slot=35;
 a.catalog.names.set('1001','name');
 a.projection.character.set(1,{pending:true});
 a.sessions.search.set(1,{query:'first'});
 a.settings.layout.active.left='equipment';
 assert.equal(b.host.client,null);
 assert.equal(b.selection.slot,null);
 assert.equal(b.catalog.names.size,0);
 assert.equal(b.projection.character.size,0);
 assert.equal(b.sessions.search.size,0);
 assert.notEqual(a.workspace,b.workspace);
 assert.notEqual(a.settings.layout,b.settings.layout);
});
test('controllers can compose before mount and UI translation reads the current shared locale',()=>{
 const state=createWorkspaceState(), ui=createWorkspaceUi({state});
 // Rendering and IPC callbacks must not start during controller construction.
 const controllers={};
 const context={state,ui,controllers};
 controllers.project=createProjectController(context);
 controllers.tools=createToolsController(context);
 controllers.damage=createDamageController(context);
 controllers.equipment=createEquipmentController(context);
 controllers.projection=createProjectionController(context);
 assert.equal(typeof controllers.project.setNativeHost,'function');
 assert.equal(typeof controllers.tools.setQueryTransport,'function');
 assert.equal(typeof controllers.tools.setReplayAdapter,'function');
 assert.equal(typeof controllers.damage.results,'function');
 assert.equal(typeof controllers.equipment.equipment,'function');
 assert.equal(typeof controllers.projection.paintCharacterProjection,'function');
 state.settings.locale='zh-TW';const zh=ui.t('workspace.about');
 state.settings.locale='en-US';assert.notEqual(ui.t('workspace.about'),zh);
});
