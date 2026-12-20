package io.kalkan.dpi.ui

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.AutoMode
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.Shield
import androidx.compose.material.icons.filled.Tune
import androidx.compose.material3.CenterAlignedTopAppBar
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.core.content.ContextCompat
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import androidx.navigation.NavGraph.Companion.findStartDestination
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.currentBackStackEntryAsState
import androidx.navigation.compose.rememberNavController
import io.kalkan.dpi.AppContainer
import io.kalkan.dpi.container
import io.kalkan.dpi.ui.screens.AppPickerScreen
import io.kalkan.dpi.ui.screens.AppPickerViewModel
import io.kalkan.dpi.ui.screens.AutomationScreen
import io.kalkan.dpi.ui.screens.AutomationViewModel
import io.kalkan.dpi.ui.screens.ConnectionScreen
import io.kalkan.dpi.ui.screens.ConnectionViewModel
import io.kalkan.dpi.ui.screens.FinderSection
import io.kalkan.dpi.ui.screens.FinderViewModel
import io.kalkan.dpi.ui.screens.SettingsScreen
import io.kalkan.dpi.ui.screens.SettingsViewModel
import io.kalkan.dpi.ui.screens.StrategiesScreen
import io.kalkan.dpi.ui.screens.StrategiesViewModel
import io.kalkan.dpi.ui.theme.KalkanTheme

enum class Tab(val route: String, val label: String, val icon: ImageVector) {
    Connection("connection", "Bağlantı", Icons.Filled.Shield),
    Strategies("strategies", "Stratejiler", Icons.Filled.Tune),
    Automation("automation", "Otomasyon", Icons.Filled.AutoMode),
    Settings("settings", "Ayarlar", Icons.Filled.Settings),
}

const val ROUTE_APPS = "apps"

val visibleTabs = Tab.entries.toList()

class MainActivity : ComponentActivity() {
    private val notifPermission = registerForActivityResult(ActivityResultContracts.RequestPermission()) {}

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        if (Build.VERSION.SDK_INT >= 33 &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            notifPermission.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
        val c = container
        setContent { KalkanTheme { KalkanRoot(c) } }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun KalkanRoot(c: AppContainer) {
    val nav = rememberNavController()
    val entry by nav.currentBackStackEntryAsState()
    val route = entry?.destination?.route
    val current = Tab.entries.firstOrNull { it.route == route } ?: if (route == ROUTE_APPS) Tab.Settings else Tab.Connection
    val factory = viewModelFactory {
        initializer { ConnectionViewModel(c) }
        initializer { StrategiesViewModel(c) }
        initializer { SettingsViewModel(c) }
        initializer { AppPickerViewModel(c) }
        initializer { AutomationViewModel(c) }
        initializer { FinderViewModel(c) }
    }
    Scaffold(
        topBar = { CenterAlignedTopAppBar(title = { Text(if (route == ROUTE_APPS) "Özel uygulama listesi" else if (current == Tab.Connection) "Kalkan DPI" else current.label) }) },
        bottomBar = {
            NavigationBar {
                visibleTabs.forEach { tab ->
                    NavigationBarItem(
                        selected = current == tab,
                        onClick = {
                            nav.navigate(tab.route) {
                                popUpTo(nav.graph.findStartDestination().id) { saveState = true }
                                launchSingleTop = true
                                restoreState = true
                            }
                        },
                        icon = { Icon(tab.icon, contentDescription = tab.label) },
                        label = { Text(tab.label) },
                    )
                }
            }
        },
    ) { padding ->
        NavHost(nav, startDestination = Tab.Connection.route, modifier = Modifier.padding(padding)) {
            composable(Tab.Connection.route) { ConnectionScreen(viewModel(factory = factory)) }
            composable(Tab.Strategies.route) {
                val finder: FinderViewModel = viewModel(factory = factory)
                StrategiesScreen(viewModel(factory = factory), header = { FinderSection(finder) })
            }
            composable(Tab.Automation.route) { AutomationScreen(viewModel(factory = factory)) }
            composable(Tab.Settings.route) { SettingsScreen(viewModel(factory = factory), onOpenAppPicker = { nav.navigate(ROUTE_APPS) }) }
            composable(ROUTE_APPS) { AppPickerScreen(viewModel(factory = factory)) }
        }
    }
}
