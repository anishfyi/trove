package co.velofy.trove.ui

import android.graphics.Color as AndroidColor
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.AutoAwesome
import androidx.compose.material.icons.outlined.Hub
import androidx.compose.material.icons.outlined.Psychology
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material.icons.outlined.ViewAgenda
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.navigation.NavDestination.Companion.hierarchy
import androidx.navigation.NavGraph.Companion.findStartDestination
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.currentBackStackEntryAsState
import androidx.navigation.compose.rememberNavController
import co.velofy.trove.data.TroveRepository
import co.velofy.trove.ui.graph.MemoryGraphScreen
import co.velofy.trove.ui.screens.DreamStudioScreen
import co.velofy.trove.ui.screens.HomeFeedScreen
import co.velofy.trove.ui.screens.ProfileBrainScreen
import co.velofy.trove.ui.screens.SearchRecallScreen
import co.velofy.trove.ui.theme.TroveTheme
import co.velofy.trove.viewmodel.TroveViewModel

private enum class TroveTab(
    val route: String,
    val label: String,
    val icon: ImageVector
) {
    STREAM("stream", "Stream", Icons.Outlined.ViewAgenda),
    GRAPH("graph", "Graph", Icons.Outlined.Hub),
    RECALL("recall", "Recall", Icons.Outlined.Search),
    BRAIN("brain", "Brain", Icons.Outlined.Psychology),
    DREAM("dream", "Dream", Icons.Outlined.AutoAwesome)
}

class MainActivity : ComponentActivity() {

    private val viewModel: TroveViewModel by viewModels {
        TroveViewModel.Factory(TroveRepository.getInstance(applicationContext))
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()

        setContent {
            val state by viewModel.uiState.collectAsStateWithLifecycle()

            LaunchedEffect(state.isDarkMode) {
                if (state.isDarkMode) {
                    enableEdgeToEdge(
                        statusBarStyle = SystemBarStyle.dark(AndroidColor.TRANSPARENT),
                        navigationBarStyle = SystemBarStyle.dark(AndroidColor.TRANSPARENT)
                    )
                } else {
                    enableEdgeToEdge(
                        statusBarStyle = SystemBarStyle.light(
                            AndroidColor.TRANSPARENT,
                            AndroidColor.TRANSPARENT
                        ),
                        navigationBarStyle = SystemBarStyle.light(
                            AndroidColor.TRANSPARENT,
                            AndroidColor.TRANSPARENT
                        )
                    )
                }
            }

            TroveTheme(darkTheme = state.isDarkMode) {
                TroveAppShell(
                    viewModel = viewModel
                )
            }
        }
    }

    override fun onResume() {
        super.onResume()
        // Pick up any memories just saved via ShareReceiverActivity
        viewModel.refreshAll()
    }
}

@Composable
private fun TroveAppShell(viewModel: TroveViewModel) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val palette = TroveTheme.palette
    val navController = rememberNavController()
    val snackbarHostState = remember { SnackbarHostState() }

    LaunchedEffect(state.snackbarMessage) {
        val message = state.snackbarMessage ?: return@LaunchedEffect
        snackbarHostState.showSnackbar(message)
        viewModel.consumeSnackbar()
    }

    fun navigateToTab(route: String) {
        navController.navigate(route) {
            popUpTo(navController.graph.findStartDestination().id) {
                saveState = true
            }
            launchSingleTop = true
            restoreState = true
        }
    }

    Scaffold(
        modifier = Modifier.fillMaxSize(),
        containerColor = palette.bg,
        snackbarHost = { SnackbarHost(hostState = snackbarHostState) },
        bottomBar = {
            val navBackStackEntry by navController.currentBackStackEntryAsState()
            val currentDestination = navBackStackEntry?.destination
            androidx.compose.foundation.layout.Column {
                HorizontalDivider(color = palette.hairline)
                NavigationBar(
                    containerColor = palette.bg,
                    tonalElevation = 0.dp
                ) {
                    TroveTab.entries.forEach { tab ->
                        val selected = currentDestination?.hierarchy?.any { it.route == tab.route } == true
                        NavigationBarItem(
                            selected = selected,
                            onClick = { navigateToTab(tab.route) },
                            icon = {
                                Icon(
                                    imageVector = tab.icon,
                                    contentDescription = tab.label,
                                    modifier = Modifier.size(21.dp)
                                )
                            },
                            label = {
                                Text(
                                    text = tab.label,
                                    style = MaterialTheme.typography.labelSmall
                                )
                            },
                            colors = NavigationBarItemDefaults.colors(
                                selectedIconColor = palette.cobalt,
                                selectedTextColor = palette.cobalt,
                                indicatorColor = palette.cobaltTint,
                                unselectedIconColor = palette.inkMuted,
                                unselectedTextColor = palette.inkMuted
                            )
                        )
                    }
                }
            }
        }
    ) { innerPadding ->
        NavHost(
            navController = navController,
            startDestination = TroveTab.STREAM.route,
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding)
        ) {
            composable(TroveTab.STREAM.route) {
                HomeFeedScreen(
                    state = state,
                    onSwitchNamespace = viewModel::switchNamespace,
                    onToggleTheme = viewModel::toggleTheme,
                    onSelectClassFilter = viewModel::setClassFilter,
                    onToggleShowSuperseded = viewModel::toggleShowSuperseded,
                    onRemember = viewModel::rememberMemory,
                    onDeleteMemory = viewModel::deleteMemory,
                    onInspectInGraph = { nodeId ->
                        viewModel.selectGraphNode(nodeId)
                        navigateToTab(TroveTab.GRAPH.route)
                    },
                    onSyncNow = viewModel::syncNow
                )
            }

            composable(TroveTab.GRAPH.route) {
                MemoryGraphScreen(
                    graphView = state.graphView,
                    selectedNodeId = state.selectedGraphNodeId,
                    consoleMode = state.graphConsoleMode,
                    visibleEdgeKinds = state.visibleEdgeKinds,
                    onSelectNode = viewModel::selectGraphNode,
                    onToggleConsoleMode = viewModel::toggleGraphConsoleMode,
                    onToggleEdgeKind = viewModel::toggleEdgeKindFilter,
                    onSupersedeNode = viewModel::supersedeMemory,
                    onApproveInferred = viewModel::approveInferredMemory,
                    onDeclineInferred = viewModel::declineInferredMemory,
                    onDeleteNode = viewModel::deleteMemory
                )
            }

            composable(TroveTab.RECALL.route) {
                SearchRecallScreen(
                    state = state,
                    onQueryChange = viewModel::updateSearchQuery,
                    onModeChange = viewModel::setSearchMode,
                    onBudgetChange = viewModel::setRecallCharBudget,
                    onInspectNode = { nodeId ->
                        viewModel.selectGraphNode(nodeId)
                        navigateToTab(TroveTab.GRAPH.route)
                    },
                    onCopiedContext = viewModel::showSnackbar
                )
            }

            composable(TroveTab.BRAIN.route) {
                ProfileBrainScreen(
                    profile = state.userProfile,
                    onRefreshProfile = viewModel::refreshProfile,
                    onInspectNode = { nodeId ->
                        viewModel.selectGraphNode(nodeId)
                        navigateToTab(TroveTab.GRAPH.route)
                    },
                    onQuickAddToBucket = { bucket, content, memoryClass ->
                        viewModel.rememberMemory(
                            content = content,
                            memoryClass = memoryClass,
                            tagsRaw = bucket
                        )
                    }
                )
            }

            composable(TroveTab.DREAM.route) {
                DreamStudioScreen(
                    state = state,
                    onIngest = viewModel::rememberMemory,
                    onRunDream = viewModel::runDreamCycle,
                    onApproveInferred = viewModel::approveInferredMemory,
                    onDeclineInferred = viewModel::declineInferredMemory,
                    onSaveSyncConfig = viewModel::updateSyncServerConfig,
                    onTestConnection = viewModel::testServerConnection,
                    onSyncNow = viewModel::syncNow
                )
            }
        }
    }
}
